//! Native host for original Character Map grid and clipboard routines.
//! Clipboard operations refer only to an in-process scratch model.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
};
use win31_linux::abi::Defines;
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub edit: u16,
    pub font: u16,
    pub copy: u16,
    pub select: u16,
    pub close: u16,
    pub help: u16,
    pub rtf: u16,
}
impl Ids {
    pub fn read(d: &Defines) -> Option<Self> {
        Some(Self {
            edit: d.resolve("ID_STRING")?,
            font: d.resolve("ID_FONT")?,
            copy: d.resolve("ID_COPY")?,
            select: d.resolve("ID_SELECT")?,
            close: d.resolve("ID_CLOSE")?,
            help: d.resolve("ID_HELP")?,
            rtf: d.resolve("IDS_RTF")?,
        })
    }
}
#[derive(Debug, Clone)]
struct Host {
    ids: Ids,
    edit: Vec<u8>,
    range: (u16, u16),
    font: String,
    rtf_name: String,
    allow_open: bool,
    open: bool,
    blocks: BTreeMap<u16, Box<[u8]>>,
    next: u16,
    clipboard: BTreeMap<u16, Vec<u8>>,
    errors: Vec<String>,
}
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn with<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(|h| f(h.as_mut().unwrap()))
}
#[no_mangle]
pub static mut hInst: u16 = 1;
#[no_mangle]
pub static mut hstrClipboard: u16 = 0;
#[no_mangle]
pub static mut hFontClipboard: u16 = 0;
#[no_mangle]
pub static mut wCFRichText: u16 = 0;
#[no_mangle]
pub static mut fDelClipboardFont: i32 = 0;
extern "C" {
    fn charmap_hit(x: i32, y: i32, dx: i32, dy: i32) -> i32;
    fn charmap_dimension(tag: i32) -> i32;
    fn CopyString(hwnd: u16);
}
pub fn shape() -> (i32, i32, i32, i32) {
    unsafe {
        (
            charmap_dimension(0),
            charmap_dimension(1),
            charmap_dimension(2),
            charmap_dimension(3),
        )
    }
}
pub fn hit(x: i32, y: i32, w: i32, h: i32) -> u8 {
    assert!(x >= 0 && y >= 0 && x <= 32767 && y <= 32767 && w > 0 && h > 0);
    unsafe { charmap_hit(x, y, w, h) as u8 }
}
pub fn init(ids: Ids, rtf_name: &str) {
    HOST.with_borrow_mut(|h| {
        *h = Some(Host {
            ids,
            edit: Vec::new(),
            range: (0, 0),
            font: "fixed".into(),
            rtf_name: rtf_name.into(),
            allow_open: true,
            open: false,
            blocks: BTreeMap::new(),
            next: 1,
            clipboard: BTreeMap::new(),
            errors: Vec::new(),
        })
    });
    unsafe {
        hstrClipboard = 0;
        hFontClipboard = 0;
        wCFRichText = 0;
        fDelClipboardFont = 0;
    }
}
pub fn font(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 31
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' ')
    {
        return Err("invalid fixture font name".into());
    }
    with(|h| h.font = name.into());
    Ok(())
}
pub fn set_text(v: Vec<u8>, start: u16, end: u16) -> Result<(), String> {
    if v.len() > 256 || v.contains(&0) || start > end || usize::from(end) > v.len() {
        return Err("invalid fixture edit contents/range".into());
    }
    with(|h| {
        h.edit = v;
        h.range = (start, end);
    });
    Ok(())
}
pub fn text() -> Vec<u8> {
    with(|h| h.edit.clone())
}
pub fn append(ch: u8) -> Result<(), String> {
    let mut v = text();
    if v.len() == 256 || ch == 0 {
        return Err("edit buffer limit".into());
    }
    v.push(ch);
    let n = v.len() as u16;
    set_text(v, n, n)
}
pub fn copy() -> Result<(Vec<u8>, Vec<u8>), String> {
    unsafe {
        CopyString(1);
    }
    with(|h| {
        if h.errors.is_empty() && !h.open {
            Ok((
                h.clipboard.get(&1).cloned().unwrap_or_default(),
                h.clipboard.get(&0xc001).cloned().unwrap_or_default(),
            ))
        } else {
            Err(format!("copy errors {:?}", h.errors))
        }
    })
}
#[no_mangle]
pub extern "C" fn GetDlgItem(_: u16, id: i32) -> u16 {
    id as u16
}
#[no_mangle]
pub extern "C" fn GetWindowTextLength(id: u16) -> i32 {
    with(|h| {
        if id == h.ids.edit {
            h.edit.len() as i32
        } else {
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn GlobalAlloc(_: u16, size: i32) -> u16 {
    with(|h| {
        if !(1..=4096).contains(&size) || h.blocks.len() >= 16 {
            h.errors.push("invalid allocation".into());
            return 0;
        }
        let k = h.next;
        h.next = h.next.checked_add(1).expect("fixture handle limit");
        h.blocks
            .insert(k, vec![0u8; size as usize].into_boxed_slice());
        k
    })
}
#[no_mangle]
pub extern "C" fn GlobalLock(id: u16) -> *mut c_void {
    with(|h| {
        h.blocks
            .get_mut(&id)
            .map_or(std::ptr::null_mut(), |b| b.as_mut_ptr().cast())
    })
}
#[no_mangle]
pub extern "C" fn GlobalUnlock(_: u16) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn GlobalFree(id: u16) -> u16 {
    with(|h| {
        h.blocks.remove(&id);
        0
    })
}
#[no_mangle]
pub extern "C" fn GetWindowText(id: u16, out: *mut c_char, n: i32) -> i32 {
    with(|h| {
        if id == h.ids.edit && !out.is_null() && n > 0 && n <= 257 {
            let len = h.edit.len().min((n - 1) as usize);
            unsafe {
                std::ptr::copy_nonoverlapping(h.edit.as_ptr(), out.cast(), len);
                out.add(len).write(0);
            }
            len as i32
        } else {
            h.errors.push("unexpected text read".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn SendMessage(id: u16, msg: u16, _: u16, _: isize) -> u32 {
    with(|h| {
        if id == h.ids.edit && msg == 0x400 {
            u32::from(h.range.0) | (u32::from(h.range.1) << 16)
        } else {
            h.errors.push("unexpected edit message".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn SendDlgItemMessage(_: u16, id: i32, msg: u16, _: u16, data: isize) -> u32 {
    with(|h| {
        if id == i32::from(h.ids.font) {
            match msg {
                0x407 => 0,
                0x410 => 0x30000000, // neutral ANSI font, fixed/family modern
                0x408 if data != 0 => {
                    unsafe {
                        let p = data as *mut u8;
                        std::ptr::copy_nonoverlapping(h.font.as_ptr(), p, h.font.len());
                        p.add(h.font.len()).write(0);
                    }
                    h.font.len() as u32
                }
                _ => {
                    h.errors.push("unexpected combo message".into());
                    0
                }
            }
        } else {
            h.errors.push("unexpected control".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn lstrlen(s: *const c_char) -> i32 {
    unsafe { CStr::from_ptr(s).to_bytes().len() as i32 }
}
#[no_mangle]
pub extern "C" fn lstrcpy(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    let n = unsafe { CStr::from_ptr(src).to_bytes_with_nul().len() };
    unsafe {
        std::ptr::copy(src, dst, n);
    }
    dst
}
#[no_mangle]
pub extern "C" fn lstrcat(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    unsafe {
        lstrcpy(dst.add(lstrlen(dst) as usize), src);
    }
    dst
}
#[no_mangle]
pub extern "C" fn OpenClipboard(_: u16) -> i32 {
    with(|h| {
        if h.allow_open && !h.open {
            h.open = true;
            1
        } else {
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn EmptyClipboard() -> i32 {
    with(|h| {
        if h.open {
            h.clipboard.clear();
            1
        } else {
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn SetClipboardData(format: u16, id: u16) -> u16 {
    with(|h| {
        if !h.open {
            h.errors.push("clipboard not open".into());
            return 0;
        }
        if format == 0x80 && id == 0 {
            h.clipboard.insert(format, Vec::new());
            return 0;
        }
        if let Some(b) = h.blocks.remove(&id) {
            let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
            h.clipboard.insert(format, b[..end].to_vec());
            id
        } else {
            h.errors.push("clipboard handle missing".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn CloseClipboard() -> i32 {
    with(|h| {
        h.open = false;
        1
    })
}
#[no_mangle]
pub extern "C" fn DeleteObject(_: u16) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn itoa(v: i32, dst: *mut c_char, base: i32) -> *mut c_char {
    let s = if base == 16 {
        format!("{v:x}")
    } else {
        v.to_string()
    };
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), dst.cast(), s.len());
        dst.add(s.len()).write(0);
    }
    dst
}
#[no_mangle]
pub extern "C" fn LoadString(_: u16, id: u16, out: *mut c_char, n: i32) -> i32 {
    with(|h| {
        if id == h.ids.rtf && n > 0 && n <= 80 && !out.is_null() {
            let len = h.rtf_name.len().min(n as usize - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(h.rtf_name.as_ptr(), out.cast(), len);
                out.add(len).write(0);
            }
            len as i32
        } else {
            h.errors.push("unexpected string request".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn RegisterClipboardFormat(name: *const c_char) -> u16 {
    with(|h| {
        if unsafe { CStr::from_ptr(name).to_bytes() } == h.rtf_name.as_bytes() {
            0xc001
        } else {
            h.errors.push("unexpected format name".into());
            0
        }
    })
}
pub fn proof(ids: Ids, rtf_name: &str) -> Result<(), String> {
    let (cols, rows, first, last) = shape();
    if cols * rows != last - first + 1 || !(1..=64).contains(&cols) || !(1..=16).contains(&rows) {
        return Err("unexpected grid shape".into());
    }
    for row in 0..rows {
        for col in 0..cols {
            if i32::from(hit(col * 18 + 2, row * 23 + 2, 18, 23)) != first + row * cols + col {
                return Err("original hit test mismatch".into());
            }
        }
    }
    if i32::from(hit(32767, 32767, 18, 23)) != last {
        return Err("clamp mismatch".into());
    }
    init(ids, rtf_name);
    set_text(vec![b'A', b'{', b'\\', 0xa3, b'}', b'Z'], 1, 5)?;
    let (plain, rtf) = copy()?;
    if plain != vec![b'{', b'\\', 0xa3, b'}']
        || !rtf.windows(4).any(|s| s == b"\\'a3")
        || !rtf.windows(2).any(|s| s == b"\\{")
        || !rtf.windows(2).any(|s| s == b"\\}")
        || !rtf.windows(2).any(|s| s == b"\\\\")
    {
        return Err(format!("copy/rtf mismatch: {plain:?} {rtf:?}"));
    }
    set_text(b"whole".to_vec(), 0, 0)?;
    let (p, _) = copy()?;
    if p != b"whole" {
        return Err("whole copy mismatch".into());
    }
    set_text(Vec::new(), 0, 0)?;
    if copy()?.0 != b"whole" {
        return Err("empty changed clipboard".into());
    }
    set_text(b"blocked".to_vec(), 0, 0)?;
    with(|h| h.allow_open = false);
    if copy()?.0 != b"whole" {
        return Err("failed-open changed clipboard".into());
    }
    Ok(())
}
