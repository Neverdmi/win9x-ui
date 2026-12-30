//! Native Cardfile model with original sorted-card and search routines.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
    path::Path,
    ptr,
    sync::Mutex,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct Header {
    id: u32,
    line: [u8; 41],
}
impl Default for Header {
    fn default() -> Self {
        Self {
            id: 0,
            line: [0; 41],
        }
    }
}
impl Header {
    fn text(&self) -> String {
        self.line
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| char::from(*b))
            .collect()
    }
}
#[repr(C)]
struct Card {
    object: *mut c_void,
}
extern "C" {
    fn AddCurCard() -> i32;
    fn DeleteCard(i: i32);
    fn ForwardSearch();
    fn ReverseSearch();
    fn DoGoto(q: *mut u8);
}
static SERIAL: Mutex<()> = Mutex::new(());
static mut TABLE: *mut Header = ptr::null_mut();
static mut BODIES: *const BTreeMap<u32, String> = ptr::null();
static mut SELECT: (u16, u16) = (0, 0);
static mut FOUND: bool = false;
static mut NOT_FOUND: bool = false;
#[no_mangle]
static mut CurCardHead: Header = Header {
    id: 0,
    line: [0; 41],
};
#[no_mangle]
static mut cCards: i32 = 0;
#[no_mangle]
static mut iFirstCard: i32 = 0;
#[no_mangle]
static mut CardPhone: i32 = 141;
#[no_mangle]
static mut fRepeatSearch: i32 = 0;
#[no_mangle]
static mut fCase: i32 = 0;
#[no_mangle]
static mut hCards: u32 = 1;
#[no_mangle]
static mut hListWnd: u32 = 1;
#[no_mangle]
static mut hEditWnd: u32 = 2;
#[no_mangle]
static mut hCardWnd: u32 = 3;
#[no_mangle]
static mut hIndexWnd: u32 = 4;
#[no_mangle]
static mut hDlgFind: u32 = 5;
#[no_mangle]
static mut hWaitCurs: u32 = 1;
#[no_mangle]
static mut szSearch: [u8; 40] = [0; 40];
// The original reverse routine may temporarily compute a pointer immediately
// before the text start and then clamp it. Provide a real prefix allocation.
#[no_mangle]
static mut native_text: [u8; 2048] = [0; 2048];
#[no_mangle]
static mut NotEnoughMem: [u8; 64] = [0; 64];
#[no_mangle]
static mut szCardfile: [u8; 64] = [0; 64];
fn latin(s: &str) -> Option<Vec<u8>> {
    s.chars()
        .map(|c| {
            if c != '\0' && c as u32 <= 255 {
                Some(c as u8)
            } else {
                None
            }
        })
        .collect()
}
fn text(b: &[u8]) -> String {
    b.iter().map(|b| char::from(*b)).collect()
}
fn body_limit(s: &str) -> Option<Vec<u8>> {
    let b = latin(s)?;
    if b.len() <= 450
        && b.iter()
            .all(|v| *v >= 32 || matches!(*v, b'\r' | b'\n' | b'\t'))
    {
        Some(b)
    } else {
        None
    }
}
fn title_limit(s: &str) -> Option<Vec<u8>> {
    let b = latin(s)?;
    if !b.is_empty() && b.len() <= 40 && b.iter().all(|v| *v >= 32) {
        Some(b)
    } else {
        None
    }
}
#[no_mangle]
unsafe extern "C" fn GlobalLock(_: u32) -> *mut c_void {
    TABLE.cast()
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: u32) -> i32 {
    1
}
#[no_mangle]
unsafe extern "C" fn RepMov(dst: *mut u8, src: *const u8, n: i32) {
    ptr::copy(src, dst, n.max(0) as usize)
}
#[no_mangle]
unsafe extern "C" fn RepMovDown(dst: *mut u8, src: *const u8, n: i32) {
    ptr::copy(src, dst, n.max(0) as usize)
}
#[no_mangle]
unsafe extern "C" fn InitPhoneList(_: u32, i: i32) {
    iFirstCard = i.clamp(0, (cCards - 1).max(0));
    SELECT = (0, 0);
}
#[no_mangle]
unsafe extern "C" fn lstrcmp(a: *const c_char, b: *const c_char) -> i32 {
    match CStr::from_ptr(a)
        .to_bytes()
        .cmp(CStr::from_ptr(b).to_bytes())
    {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
#[no_mangle]
unsafe extern "C" fn lstrlen(s: *const c_char) -> i32 {
    CStr::from_ptr(s).to_bytes().len() as i32
}
#[no_mangle]
extern "C" fn SetCursor(_: u32) -> u32 {
    1
}
unsafe fn copy_body(id: u32, buf: *mut u8, max: usize) -> usize {
    let s = (&*BODIES).get(&id).map(String::as_str).unwrap_or("");
    let raw = latin(s).unwrap_or_default();
    let n = raw.len().min(max.saturating_sub(1));
    ptr::copy_nonoverlapping(raw.as_ptr(), buf, n);
    buf.add(n).write(0);
    n
}
#[no_mangle]
unsafe extern "C" fn GetWindowText(_: u32, b: *mut u8, max: i32) -> i32 {
    copy_body((*TABLE.add(iFirstCard as usize)).id, b, max as usize) as i32
}
#[no_mangle]
unsafe extern "C" fn ReadCurCardData(h: *const Header, c: *mut Card, b: *mut u8) -> i32 {
    (*c).object = ptr::null_mut();
    copy_body((*h).id, b, 451);
    1
}
#[no_mangle]
unsafe extern "C" fn PicDelete(c: *mut Card) {
    (*c).object = ptr::null_mut();
}
#[no_mangle]
unsafe extern "C" fn ScrollCards(_: u32, _: i32, i: i32) -> i32 {
    if i < 0 || i >= cCards {
        return 0;
    }
    iFirstCard = i;
    SELECT = (0, 0);
    FOUND = true;
    1
}
#[no_mangle]
unsafe extern "C" fn SendMessage(_: u32, msg: u32, w: u32, l: u32) -> u32 {
    match msg {
        0xb0 => (u32::from(SELECT.1) << 16) | u32::from(SELECT.0),
        0xb1 => {
            SELECT = (l as u16, (l >> 16) as u16);
            FOUND = true;
            0
        }
        0x186 => {
            if (w as i32) < cCards {
                iFirstCard = w as i32;
                SELECT = (0, 0);
                FOUND = true;
            }
            w
        }
        _ => 0,
    }
}
#[no_mangle]
extern "C" fn MessageBox(_: u32, _: *const c_char, _: *const c_char, _: u32) -> i32 {
    1
}
#[no_mangle]
unsafe extern "C" fn wsprintf(out: *mut u8, _: *const c_char, arg: *const c_char) -> i32 {
    let s = CStr::from_ptr(arg).to_bytes();
    let n = s.len().min(156);
    out.write(b'"');
    ptr::copy_nonoverlapping(s.as_ptr(), out.add(1), n);
    out.add(n + 1).write(b'"');
    out.add(n + 2).write(0);
    (n + 2) as i32
}
#[no_mangle]
extern "C" fn EnableWindow(_: u32, _: i32) -> i32 {
    1
}
#[no_mangle]
unsafe extern "C" fn BuildAndDisplayMsg(_: i32, _: *const c_char) {
    NOT_FOUND = true;
}
#[no_mangle]
extern "C" fn SetFocus(h: u32) -> u32 {
    h
}

// Single-byte ANSI host primitives for the original StrStr/StrRStr family.
// ASCII case-folding is used; DBCS and code-page-specific collation are not
// claimed. The original routines still drive all traversal/match positioning.
unsafe fn chr(s: *mut u8, word: u16, fold: bool) -> *mut u8 {
    let b = word as u8;
    if b == 0 {
        return ptr::null_mut();
    }
    let v = CStr::from_ptr(s.cast()).to_bytes();
    v.iter()
        .position(|p| {
            if fold {
                p.eq_ignore_ascii_case(&b)
            } else {
                *p == b
            }
        })
        .map(|i| s.add(i))
        .unwrap_or(ptr::null_mut())
}
#[no_mangle]
unsafe extern "C" fn StrChr(s: *mut u8, w: u16) -> *mut u8 {
    chr(s, w, false)
}
#[no_mangle]
unsafe extern "C" fn StrChrI(s: *mut u8, w: u16) -> *mut u8 {
    chr(s, w, true)
}
unsafe fn cmp(a: *const u8, b: *const u8, n: i16, fold: bool) -> i16 {
    for i in 0..n.max(0) as usize {
        let (x, y) = (*a.add(i), *b.add(i));
        let (x1, y1) = if fold {
            (x.to_ascii_lowercase(), y.to_ascii_lowercase())
        } else {
            (x, y)
        };
        if x1 != y1 {
            return i16::from(x1) - i16::from(y1);
        }
        if x == 0 || y == 0 {
            return 0;
        }
    }
    0
}
#[no_mangle]
unsafe extern "C" fn StrCmpN(a: *const u8, b: *const u8, n: i16) -> i16 {
    cmp(a, b, n, false)
}
#[no_mangle]
unsafe extern "C" fn StrCmpNI(a: *const u8, b: *const u8, n: i16) -> i16 {
    cmp(a, b, n, true)
}
#[no_mangle]
unsafe extern "C" fn ReverseScan(s: *mut u8, n: i32, b: u8) -> *mut u8 {
    for i in 0..n.max(0) as usize {
        let p = s.sub(i);
        if *p == b {
            return p;
        }
    }
    ptr::null_mut()
}
#[no_mangle]
unsafe extern "C" fn StrEndN(s: *mut u8, n: i32) -> *mut u8 {
    let mut p = s;
    for _ in 0..n.max(0) {
        if *p == 0 {
            break;
        }
        p = p.add(1);
    }
    p
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u32,
    pub title: String,
    pub body: String,
}
pub struct Cardfile {
    next: u32,
    heads: Vec<Header>,
    bodies: BTreeMap<u32, String>,
    selected: usize,
    selection: (u16, u16),
    last_search: String,
}
impl Default for Cardfile {
    fn default() -> Self {
        Self {
            next: 1,
            heads: vec![],
            bodies: BTreeMap::new(),
            selected: 0,
            selection: (0, 0),
            last_search: String::new(),
        }
    }
}
impl Cardfile {
    fn run<R>(&mut self, action: impl FnOnce() -> R) -> (R, bool, bool) {
        let _lock = SERIAL.lock().unwrap();
        let mut heads = self.heads.clone();
        heads.push(Header::default());
        unsafe {
            TABLE = heads.as_mut_ptr();
            BODIES = &self.bodies;
            cCards = self.heads.len() as i32;
            iFirstCard = self.selected as i32;
            SELECT = self.selection;
            FOUND = false;
            NOT_FOUND = false;
            CardPhone = 141;
            let r = action();
            self.selected = iFirstCard as usize;
            self.selection = SELECT;
            let (found, failed) = (FOUND, NOT_FOUND);
            heads.truncate(cCards.max(0) as usize);
            self.heads = heads;
            TABLE = ptr::null_mut();
            BODIES = ptr::null();
            (r, found, failed)
        }
    }
    pub fn entries(&self) -> Vec<Entry> {
        self.heads
            .iter()
            .map(|h| Entry {
                id: h.id,
                title: h.text(),
                body: self.bodies.get(&h.id).cloned().unwrap_or_default(),
            })
            .collect()
    }
    pub fn selected_index(&self) -> usize {
        self.selected
    }
    pub fn selection(&self) -> (u16, u16) {
        self.selection
    }
    pub fn current(&self) -> Option<Entry> {
        self.heads.get(self.selected).map(|h| Entry {
            id: h.id,
            title: h.text(),
            body: self.bodies.get(&h.id).cloned().unwrap_or_default(),
        })
    }
    pub fn select(&mut self, i: usize) -> bool {
        if i >= self.heads.len() {
            return false;
        }
        self.selected = i;
        self.selection = (0, 0);
        true
    }
    pub fn add(&mut self, title: &str, body: &str) -> Result<usize, &'static str> {
        if self.heads.len() >= 512 {
            return Err("card count limit");
        }
        let raw = title_limit(title).ok_or("invalid card title")?;
        body_limit(body).ok_or("invalid card body")?;
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or("card id limit")?;
        self.bodies.insert(id, body.into());
        let mut line = [0u8; 41];
        line[..raw.len()].copy_from_slice(&raw);
        let (idx, _, _) = self.run(|| unsafe {
            CurCardHead = Header { id, line };
            AddCurCard()
        });
        Ok(idx as usize)
    }
    pub fn delete(&mut self) -> bool {
        let Some(h) = self.heads.get(self.selected) else {
            return false;
        };
        let id = h.id;
        let i = self.selected as i32;
        self.run(|| unsafe { DeleteCard(i) });
        self.bodies.remove(&id);
        true
    }
    pub fn rename(&mut self, title: &str) -> Result<(), &'static str> {
        let raw = title_limit(title).ok_or("invalid card title")?;
        let id = self.heads.get(self.selected).ok_or("no card")?.id;
        let i = self.selected as i32;
        let mut line = [0u8; 41];
        line[..raw.len()].copy_from_slice(&raw);
        self.run(|| unsafe {
            DeleteCard(i);
            CurCardHead = Header { id, line };
            AddCurCard();
        });
        Ok(())
    }
    pub fn goto(&mut self, query: &str) -> bool {
        let Some(mut q) = latin(query) else {
            return false;
        };
        if q.is_empty() || q.len() > 39 || self.heads.is_empty() {
            return false;
        }
        q.extend([0, 0]);
        let (_, ok, no) = self.run(|| unsafe { DoGoto(q.as_mut_ptr()) });
        ok && !no
    }
    pub fn find(&mut self, query: &str, reverse: bool, case_sensitive: bool, repeat: bool) -> bool {
        let Some(q) = latin(query) else {
            return false;
        };
        if q.is_empty() || q.len() > 39 || self.heads.is_empty() {
            return false;
        }
        self.last_search = query.into();
        let (_, ok, no) = self.run(|| unsafe {
            szSearch = [0; 40];
            ptr::copy_nonoverlapping(q.as_ptr(), (&raw mut szSearch).cast(), q.len());
            fCase = i32::from(case_sensitive);
            fRepeatSearch = i32::from(repeat);
            if reverse {
                ReverseSearch()
            } else {
                ForwardSearch()
            }
        });
        ok && !no
    }
    pub fn repeat(&mut self, reverse: bool, case_sensitive: bool) -> bool {
        let q = self.last_search.clone();
        self.find(&q, reverse, case_sensitive, true)
    }
    pub fn edit(&mut self, c: char) -> bool {
        let Some(h) = self.heads.get(self.selected) else {
            return false;
        };
        let body = self.bodies.entry(h.id).or_default();
        let mut chars = body.chars().collect::<Vec<_>>();
        let (mut lo, hi) = (
            usize::from(self.selection.0).min(chars.len()),
            usize::from(self.selection.1).min(chars.len()),
        );
        if lo > hi {
            return false;
        }
        chars.drain(lo..hi);
        if c == '\u{8}' {
            if lo == hi && lo > 0 {
                lo -= 1;
                chars.remove(lo);
            }
        } else if c == '\n' || c == '\t' || (!c.is_control() && c as u32 <= 255) {
            chars.insert(lo, c);
            lo += 1;
        } else {
            return false;
        }
        let s = chars.into_iter().collect::<String>();
        if body_limit(&s).is_none() {
            return false;
        }
        *body = s;
        self.selection = (lo as u16, lo as u16);
        true
    }
    pub fn caret_end(&mut self) {
        let n = self
            .current()
            .map(|e| e.body.chars().count() as u16)
            .unwrap_or(0);
        self.selection = (n, n);
    }
}
/// Strict text-only MGC/RRG compatibility. Graphics and OLE records are not
/// interpreted or silently discarded.
pub fn parse_crd(bytes: &[u8]) -> Result<Cardfile, &'static str> {
    if bytes.len() > 1024 * 1024 || bytes.len() < 5 {
        return Err("invalid CRD size");
    }
    let count_offset = match &bytes[..3] {
        b"MGC" => 3,
        b"RRG" => 7,
        _ => return Err("unsupported CRD signature"),
    };
    fn word(b: &[u8], p: usize) -> Result<u16, &'static str> {
        Ok(u16::from_le_bytes(
            b.get(p..p + 2).ok_or("truncated CRD")?.try_into().unwrap(),
        ))
    }
    fn long(b: &[u8], p: usize) -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(
            b.get(p..p + 4).ok_or("truncated CRD")?.try_into().unwrap(),
        ))
    }
    let count = word(bytes, count_offset)? as usize;
    let head = count_offset + 2;
    let floor = head + count * 52;
    if count > 512 || floor > bytes.len() {
        return Err("invalid CRD header table");
    }
    let mut seen = Vec::<(usize, usize)>::new();
    let mut c = Cardfile::default();
    for i in 0..count {
        let h = head + i * 52;
        let off = long(bytes, h + 6)? as usize;
        if off < floor || off.checked_add(4).is_none_or(|e| e > bytes.len()) {
            return Err("invalid card data offset");
        }
        if word(bytes, off)? != 0 {
            return Err("embedded card artwork/OLE unsupported");
        }
        let len = word(bytes, off + 2)? as usize;
        let end = off + 4 + len;
        if len > 450 || end > bytes.len() || seen.iter().any(|(a, b)| off < *b && end > *a) {
            return Err("invalid/overlapping text card data");
        }
        seen.push((off, end));
        let title = &bytes[h + 11..h + 52];
        let n = title
            .iter()
            .position(|b| *b == 0)
            .ok_or("unterminated card title")?;
        let body = text(&bytes[off + 4..end]).replace("\r\n", "\n");
        c.add(&text(&title[..n]), &body)?;
    }
    Ok(c)
}
pub fn read_crd(path: impl AsRef<Path>) -> Result<Cardfile, Box<dyn std::error::Error>> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut b)?;
    Ok(parse_crd(&b)?)
}
pub fn encode_mgc(file: &Cardfile) -> Result<Vec<u8>, &'static str> {
    let entries = file.entries();
    if entries.len() > 512 {
        return Err("card count limit");
    }
    let mut out = vec![0u8; 5 + 52 * entries.len()];
    out[..3].copy_from_slice(b"MGC");
    out[3..5].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    for (i, e) in entries.iter().enumerate() {
        let title = title_limit(&e.title).ok_or("invalid title")?;
        let normalized = e.body.replace("\r\n", "\n").replace('\n', "\r\n");
        let body = body_limit(&normalized).ok_or("body too long for CRD")?;
        let h = 5 + i * 52;
        let off = out.len() as u32;
        out[h + 6..h + 10].copy_from_slice(&off.to_le_bytes());
        out[h + 11..h + 11 + title.len()].copy_from_slice(&title);
        out.extend([0, 0]);
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend(body);
    }
    Ok(out)
}
pub fn save_new(file: &Cardfile, path: impl AsRef<Path>) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let data = encode_mgc(file)?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(&data)?;
    f.sync_all()?;
    Ok(())
}
pub fn proof() {
    let mut c = Cardfile::default();
    c.add("Zebra", "last alpha").unwrap();
    c.add("Apple", "First Alpha then alpha").unwrap();
    c.add("Mango", "mango body").unwrap();
    assert_eq!(
        c.entries()
            .iter()
            .map(|e| e.title.as_str())
            .collect::<Vec<_>>(),
        ["Apple", "Mango", "Zebra"]
    );
    c.select(0);
    assert!(c.find("alpha", false, false, false));
    assert_eq!(c.selection(), (6, 11));
    assert!(c.repeat(false, false));
    assert_eq!(c.selection(), (17, 22));
    assert!(c.repeat(false, false));
    assert_eq!(c.current().unwrap().title, "Zebra");
    assert_eq!(c.selection(), (5, 10));
    assert!(c.repeat(true, false));
    assert_eq!(c.current().unwrap().title, "Apple");
    assert_eq!(c.selection(), (17, 22));
    assert!(c.goto("MAN"));
    assert_eq!(c.current().unwrap().title, "Mango");
    assert!(c.rename("Aardvark").is_ok());
    assert_eq!(c.current().unwrap().title, "Aardvark");
    assert!(!c.find("no-match", false, false, false));
    assert!(c.delete());
    assert_eq!(c.entries().len(), 2);
    let d = encode_mgc(&c).unwrap();
    let c2 = parse_crd(&d).unwrap();
    assert_eq!(
        c.entries()
            .iter()
            .map(|e| (&e.title, &e.body))
            .collect::<Vec<_>>(),
        c2.entries()
            .iter()
            .map(|e| (&e.title, &e.body))
            .collect::<Vec<_>>()
    );
    let mut bad = d.clone();
    bad[11..15].copy_from_slice(&0u32.to_le_bytes());
    assert!(parse_crd(&bad).is_err());
}
#[cfg(test)]
mod tests {
    #[test]
    fn original() {
        super::proof();
    }
}
