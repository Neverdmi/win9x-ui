//! Local port of original Notepad file lifecycle and Search routines.
//! The old code sees only a bounded in-memory edit buffer and virtual file.
#![allow(non_snake_case, non_upper_case_globals)]
use std::error::Error;
use std::{
    ffi::{c_char, CStr, CString},
    path::Path,
    sync::Mutex,
};
const MAX: usize = 65535;
const HANDLE: i32 = 1;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[repr(C)]
pub struct OFStruct {
    path: [c_char; 128],
}
#[no_mangle]
pub static mut rgbOpen: OFStruct = OFStruct { path: [0; 128] };
#[no_mangle]
pub static mut hEdit: i32 = HANDLE;
#[no_mangle]
pub static mut hwndEdit: i32 = 1;
#[no_mangle]
pub static mut hwndNP: i32 = 2;
#[no_mangle]
pub static mut hDlgFind: i32 = 0;
#[no_mangle]
pub static mut hWaitCursor: i32 = 1;
#[no_mangle]
pub static mut fp: i32 = 1;
#[no_mangle]
pub static mut fUntitled: i32 = 1;
#[no_mangle]
pub static mut fCase: i32 = 0;
#[no_mangle]
pub static mut fReverse: i32 = 0;
#[no_mangle]
pub static mut wEmSetHandle: u16 = 0;
#[no_mangle]
pub static mut szFileName: [c_char; 128] = [0; 128];
#[no_mangle]
pub static mut szSearch: [c_char; 32] = [0; 32];
static EMPTY: &[u8] = b"\0";
#[no_mangle]
pub static mut szNN: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szCREATEERR: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szWE: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szFTL: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szDiskError: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szINF: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szUntitled: *const c_char = std::ptr::null();
#[no_mangle]
pub static mut szCFS: *const c_char = std::ptr::null();
#[derive(Clone)]
struct Host {
    text: Box<[u8]>,
    input: Vec<u8>,
    saved: Vec<u8>,
    pos: usize,
    sel: (usize, usize),
    alerts: u32,
    title: String,
    modified: bool,
    time: CString,
    date: CString,
}
impl Host {
    fn new(input: Vec<u8>, time: &str, date: &str) -> Result<Self> {
        Ok(Self {
            text: vec![0; MAX + 8].into_boxed_slice(),
            input,
            saved: vec![],
            pos: 0,
            sel: (0, 0),
            alerts: 0,
            title: String::new(),
            modified: false,
            time: CString::new(time)?,
            date: CString::new(date)?,
        })
    }
    fn len(&self) -> usize {
        self.text
            .iter()
            .position(|x| *x == 0)
            .unwrap_or(MAX)
            .min(MAX)
    }
    fn bytes(&self) -> Vec<u8> {
        self.text[..self.len()].to_vec()
    }
    fn set(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(MAX);
        self.text.fill(0);
        self.text[..n].copy_from_slice(&bytes[..n]);
        self.sel = (0, 0);
    }
    fn replace(&mut self, bytes: &[u8]) {
        let old = self.bytes();
        let a = self.sel.0.min(old.len());
        let b = self.sel.1.min(old.len()).max(a);
        let n = a + bytes.len() + old.len() - b;
        if n > MAX {
            return;
        }
        let mut v = Vec::with_capacity(n);
        v.extend_from_slice(&old[..a]);
        v.extend_from_slice(bytes);
        v.extend_from_slice(&old[b..]);
        self.set(&v);
        self.sel = (a + bytes.len(), a + bytes.len());
        self.modified = true;
    }
}
static HOST: Mutex<Option<Host>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());
fn host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    f(HOST.lock().unwrap().as_mut().expect("notepad session"))
}
fn packed(a: usize, b: usize) -> isize {
    ((a & 0xffff) | ((b & 0xffff) << 16)) as isize
}
unsafe fn s<'a>(p: *const c_char) -> &'a [u8] {
    if p.is_null() {
        &[]
    } else {
        CStr::from_ptr(p).to_bytes()
    }
}
#[no_mangle]
pub unsafe extern "C" fn SendMessage(_: i32, msg: u16, w: u16, l: isize) -> isize {
    host(|h| match msg {
        0x000e => h.len() as isize,
        0x000c => {
            h.set(s(l as *const c_char));
            1
        }
        0x000b => 1,
        0x0115 => 0,
        0x0400 => packed(h.sel.0, h.sel.1),
        0x0401 => {
            let n = h.len();
            let a = (l as usize & 0xffff).min(n);
            let b = ((l as usize >> 16) & 0xffff).min(n);
            h.sel = (a.min(b), a.max(b));
            0
        }
        0x0409 => {
            h.modified = w != 0;
            0
        }
        0x040b => {
            if w == 0 {
                return 0;
            };
            h.text[..h.len()]
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .nth(w as usize - 1)
                .map(|(i, _)| (i + 1) as isize)
                .unwrap_or(-1)
        }
        0x040c => {
            h.modified = false;
            1
        }
        0x040d => HANDLE as isize,
        0x0412 => {
            h.replace(s(l as *const c_char));
            1
        }
        0x0415 => 1,
        0x0418 => 0,
        0x0419 => h.text[..(w as usize).min(h.len())]
            .iter()
            .filter(|b| **b == b'\n')
            .count() as isize,
        _ => 0,
    })
}
#[no_mangle]
pub unsafe extern "C" fn PostMessage(a: i32, m: u16, w: u16, l: isize) -> isize {
    SendMessage(a, m, w, l)
}
#[no_mangle]
pub extern "C" fn SetCursor(_: i32) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn AlertBox(
    _: i32,
    _: *const c_char,
    _: *const c_char,
    _: *const c_char,
    _: i32,
) -> i32 {
    host(|h| h.alerts += 1);
    0
}
#[no_mangle]
pub extern "C" fn LocalReAlloc(_: i32, n: u32, _: i32) -> i32 {
    if n as usize <= MAX + 1 {
        HANDLE
    } else {
        0
    }
}
#[no_mangle]
pub extern "C" fn LocalLock(_: i32) -> *mut c_char {
    host(|h| h.text.as_mut_ptr() as *mut c_char)
}
#[no_mangle]
pub extern "C" fn LocalUnlock(_: i32) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn _llseek(_: i32, n: i64, mode: i32) -> i64 {
    host(|h| {
        let p = match mode {
            0 => n,
            1 => h.pos as i64 + n,
            2 => h.input.len() as i64 + n,
            _ => -1,
        };
        if p < 0 || p > MAX as i64 + 1 {
            return -1;
        }
        h.pos = p as usize;
        p
    })
}
#[no_mangle]
pub unsafe extern "C" fn _lread(_: i32, p: *mut c_char, n: u32) -> u32 {
    host(|h| {
        let end = (h.pos + n as usize).min(h.input.len());
        if end < h.pos {
            return 0;
        }
        let len = end - h.pos;
        std::ptr::copy_nonoverlapping(h.input[h.pos..end].as_ptr(), p as *mut u8, len);
        h.pos = end;
        len as u32
    })
}
#[no_mangle]
pub unsafe extern "C" fn _lwrite(_: i32, p: *const c_char, n: u32) -> u32 {
    host(|h| {
        if n == 0 {
            h.saved.truncate(h.pos);
            return 0;
        }
        let end = h.pos + n as usize;
        if end > MAX {
            return 0;
        }
        h.saved.resize(end, 0);
        std::ptr::copy_nonoverlapping(p as *const u8, h.saved[h.pos..end].as_mut_ptr(), n as usize);
        h.pos = end;
        n
    })
}
#[no_mangle]
pub extern "C" fn _lclose(_: i32) -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn _lopen(_: *const c_char, _: i32) -> i32 {
    host(|h| {
        h.pos = 0;
        h.saved.clear();
    });
    HANDLE
}
#[no_mangle]
pub extern "C" fn _lcreat(a: *const c_char, b: i32) -> i32 {
    _lopen(a, b)
}
#[no_mangle]
pub extern "C" fn OpenFile(_: *const c_char, _: *mut OFStruct, mode: u32) -> i32 {
    if mode & 2 != 0 {
        host(|h| {
            h.pos = 0;
            h.saved.clear();
        });
    }
    HANDLE
}
#[no_mangle]
pub extern "C" fn Remove(_: *mut c_char) -> i32 {
    0
} // no filesystem deletion exists in this bridge
#[no_mangle]
pub extern "C" fn AnsiToOem(a: *mut c_char, _: *mut c_char) -> *mut c_char {
    a
}
#[no_mangle]
pub extern "C" fn OemToAnsi(a: *mut c_char, _: *mut c_char) -> *mut c_char {
    a
}
#[no_mangle]
pub extern "C" fn SetScrollPos(_: i32, _: i32, _: i32, _: i32) -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn InvalidateRect(_: i32, _: *mut std::ffi::c_void, _: i32) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn UpdateWindow(_: i32) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn CheckSave(_: i32) -> i32 {
    host(|h| i32::from(!h.modified))
}
#[no_mangle]
pub unsafe extern "C" fn SetTitle(p: *const c_char) {
    host(|h| h.title = String::from_utf8_lossy(s(p)).into_owned());
}
#[no_mangle]
pub unsafe extern "C" fn lstrlen(p: *const c_char) -> i32 {
    s(p).len() as i32
}
#[no_mangle]
pub unsafe extern "C" fn lstrcpy(p: *mut c_char, q: *const c_char) -> *mut c_char {
    let x = s(q);
    std::ptr::copy(x.as_ptr(), p as *mut u8, x.len());
    *p.add(x.len()) = 0;
    p
}
#[no_mangle]
pub unsafe extern "C" fn lstrcat(p: *mut c_char, q: *const c_char) -> *mut c_char {
    lstrcpy(p.add(s(p).len()), q);
    p
}
#[no_mangle]
pub unsafe extern "C" fn AnsiPrev(start: *const c_char, p: *mut c_char) -> *mut c_char {
    if p as usize > start as usize {
        p.sub(1)
    } else {
        p
    }
}
fn eq(a: &[u8], b: &[u8], case: bool) -> bool {
    if case {
        a == b
    } else {
        a.eq_ignore_ascii_case(b)
    }
}
unsafe fn find(
    p: *mut c_char,
    end: Option<*mut c_char>,
    key: *const c_char,
    case: bool,
    rev: bool,
) -> *mut c_char {
    let a = s(p);
    let b = s(key);
    if b.is_empty() {
        return std::ptr::null_mut();
    }
    let limit = end
        .map(|x| (x as usize).saturating_sub(p as usize).min(a.len()))
        .unwrap_or(a.len());
    let mut it = a
        .windows(b.len())
        .enumerate()
        .filter(|(i, x)| *i < limit && eq(x, b, case));
    let out = if rev { it.next_back() } else { it.next() };
    out.map(|(i, _)| p.add(i)).unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub unsafe extern "C" fn StrStr(p: *mut c_char, q: *const c_char) -> *mut c_char {
    find(p, None, q, true, false)
}
#[no_mangle]
pub unsafe extern "C" fn StrStrI(p: *mut c_char, q: *const c_char) -> *mut c_char {
    find(p, None, q, false, false)
}
#[no_mangle]
pub unsafe extern "C" fn StrRStr(p: *mut c_char, e: *mut c_char, q: *const c_char) -> *mut c_char {
    find(p, Some(e), q, true, true)
}
#[no_mangle]
pub unsafe extern "C" fn StrRStrI(p: *mut c_char, e: *mut c_char, q: *const c_char) -> *mut c_char {
    find(p, Some(e), q, false, true)
}
#[no_mangle]
pub unsafe extern "C" fn GetDateTime(t: *mut c_char, d: *mut c_char) {
    host(|h| {
        std::ptr::copy_nonoverlapping(h.time.as_ptr(), t, h.time.as_bytes_with_nul().len());
        std::ptr::copy_nonoverlapping(h.date.as_ptr(), d, h.date.as_bytes_with_nul().len());
    });
}
extern "C" {
    fn LoadFile(p: *mut c_char) -> i32;
    fn SaveFile(hwnd: i32, p: *mut c_char, saveas: i32) -> i32;
    fn New(check: i32);
    fn Search(key: *mut c_char);
    fn InsertDateTime(crlf: i32);
    fn AddExt(p: *mut c_char);
}
pub struct Session {
    _guard: std::sync::MutexGuard<'static, ()>,
}
impl Session {
    pub fn new(input: Vec<u8>, title: &str, time: &str, date: &str) -> Result<Self> {
        if input.len() > MAX || title.len() > 120 || time.len() >= 12 || date.len() >= 11 {
            return Err("original Notepad limits exceeded".into());
        }
        let guard = SERIAL.lock().unwrap();
        *HOST.lock().unwrap() = Some(Host::new(input, time, date)?);
        let session = Self { _guard: guard };
        unsafe {
            fp = HANDLE;
            fUntitled = 1;
            fCase = 0;
            fReverse = 0;
            wEmSetHandle = 0;
            szUntitled = b"Untitled\0".as_ptr() as *const c_char;
            szNN = EMPTY.as_ptr() as *const c_char;
            szCREATEERR = szNN;
            szWE = szNN;
            szFTL = szNN;
            szDiskError = szNN;
            szINF = szNN;
            szCFS = szNN;
            let mut path = CString::new(title)?.into_bytes_with_nul();
            if LoadFile(path.as_mut_ptr() as *mut c_char) == 0 {
                return Err("original LoadFile failed".into());
            }
        }
        Ok(session)
    }
    pub fn text(&self) -> Vec<u8> {
        host(|h| h.bytes())
    }
    pub fn selection(&self) -> (usize, usize) {
        host(|h| h.sel)
    }
    pub fn title(&self) -> String {
        host(|h| h.title.clone())
    }
    pub fn modify(&self) -> bool {
        host(|h| h.modified)
    }
    pub fn set_selection(&mut self, a: usize, b: usize) {
        host(|h| {
            let n = h.len();
            h.sel = (a.min(b).min(n), a.max(b).min(n));
        });
    }
    pub fn search(&mut self, key: &str, case: bool, reverse: bool) -> Result<bool> {
        if key.len() > 31 || key.is_empty() || !key.is_ascii() {
            return Err("search key must be 1..31 ASCII bytes".into());
        }
        let mut key = CString::new(key)?.into_bytes_with_nul();
        let before = host(|h| h.alerts);
        unsafe {
            fCase = i32::from(case);
            fReverse = i32::from(reverse);
            Search(key.as_mut_ptr() as *mut c_char);
        }
        Ok(before == host(|h| h.alerts))
    }
    pub fn replace(&mut self, bytes: &[u8]) {
        host(|h| h.replace(bytes));
    }
    pub fn new_doc(&mut self) -> bool {
        unsafe { New(1) };
        unsafe { fUntitled != 0 }
    }
    pub fn date(&mut self) {
        unsafe { InsertDateTime(0) }
    }
    pub fn original_save(&mut self, name: &str) -> Result<Vec<u8>> {
        if name.len() > 120 {
            return Err("filename too long".into());
        }
        let mut path = CString::new(name)?.into_bytes_with_nul();
        if unsafe { SaveFile(2, path.as_mut_ptr() as *mut c_char, 1) } == 0 {
            return Err("original SaveFile failed".into());
        }
        Ok(host(|h| h.saved.clone()))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        HOST.lock().unwrap().take();
    }
}
pub fn add_extension(name: &str) -> Result<String> {
    if name.len() > 120 || !name.is_ascii() || name.as_bytes().contains(&0) {
        return Err("filename limit".into());
    }
    let mut b = [0u8; 128];
    b[..name.len()].copy_from_slice(name.as_bytes());
    unsafe { AddExt(b.as_mut_ptr() as *mut c_char) };
    Ok(String::from_utf8(
        b[..b.iter().position(|x| *x == 0).unwrap_or(128)].to_vec(),
    )?)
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
    c.map_window(win)?.check()?;
    let mut state = State::new(menu);
    let mut query = String::new();
    let mut finding = false;
    let mut status = String::new();
    let mut top_line = 0usize;
    let mut drag_anchor = None;
    let draw = |w: u16,
                h: u16,
                session: &Session,
                state: &State,
                query: &str,
                finding: bool,
                status: &str,
                top_line: usize|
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
            let t: Vec<_> = s
                .iter()
                .take(250)
                .map(|b| if (32..=126).contains(b) { *b } else { b'?' })
                .collect();
            c.change_gc(gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
            c.image_text8(win, gc, x, y, &t)?;
            Ok(())
        };
        let bytes = session.text();
        let (sel_a, sel_b) = session.selection();
        let cols = ((w.saturating_sub(12) / 6).max(1) as usize).min(250);
        let rows = ((h.saturating_sub(BAR_H + 38) / 16).max(1) as usize).min(120);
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
            let visible = &line[..line.len().min(cols)];
            txt(6, y, visible, ink, bg)?;
            let a = sel_a.saturating_sub(offset).min(visible.len());
            let b = sel_b.saturating_sub(offset).min(visible.len());
            if a < b {
                txt(6 + a as i16 * 6, y, &visible[a..b], bg, hi)?;
            }
            if sel_a == sel_b && sel_a >= offset && sel_a <= offset + visible.len() {
                fill(6 + (sel_a - offset) as i16 * 6, y - 12, 1, 14, ink)?;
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
        draw(w, h, &session, &state, "", false, "", 0)?;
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
        top_line = top_line.min(notepad_lines(&session.text()).len().saturating_sub(1));
        draw(w, h, &session, &state, &query, finding, &status, top_line)?;
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ConfigureNotify(e) => {
                w = e.width.max(120);
                h = e.height.max(120);
            }
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                if !state.is_open() {
                    let count = notepad_lines(&session.text()).len();
                    let rows = ((h.saturating_sub(BAR_H + 38) / 16).max(1) as usize).min(120);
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
                let col = ((e.event_x - 3).max(0) / 6) as usize;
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
                let col = ((e.event_x - 3).max(0) / 6) as usize;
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
                                    host(|h| h.modified = true);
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
                                        host(|h| h.modified = true);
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
                        let page = ((h.saturating_sub(BAR_H + 38) / 16).max(1) as usize).min(120);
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
                let rows = ((h.saturating_sub(BAR_H + 38) / 16).max(1) as usize).min(120);
                if row < top_line {
                    top_line = row;
                }
                if row >= top_line + rows {
                    top_line = row + 1 - rows;
                }
            }
            _ => {}
        }
    }
}
