//! Native host boundary for original Clipboard Viewer routines.
//! All clipboard operations are in-memory fixture operations; never use host selections.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
    sync::Mutex,
};
pub const AUTO: u16 = 0x400;
pub const CLEAR: u16 = 0x401;
pub const SAVE: u16 = 0x403;
pub const TEXT: u16 = 1;
pub const OEM: u16 = 7;
pub const CUSTOM: u16 = 0xc001;
#[no_mangle]
pub static mut CurSelFormat: u16 = AUTO;
#[no_mangle]
pub static mut hMainMenu: u16 = 1;
#[no_mangle]
pub static mut hDispMenu: u16 = 0;
#[no_mangle]
pub static mut hInst: u16 = 1;
#[no_mangle]
pub static mut cxChar: i32 = 6;
#[no_mangle]
pub static mut cxMaxCharWidth: i32 = 6;
extern "C" {
    fn GetBestFormat(f: u16) -> u16;
    fn ClearClipboard(w: u16) -> i32;
    fn UpdateCBMenu(w: u16);
    fn CchLine(dc: u16, buf: *mut c_char, src: *const c_char, max: i32, width: u16) -> i32;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatItem {
    pub id: u16,
    pub name: String,
    pub flags: u16,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub items: Vec<FormatItem>,
    pub enabled: BTreeMap<u16, bool>,
    pub checked: u16,
    pub format_count: usize,
    pub prompts: Vec<(String, String)>,
    pub invalidations: usize,
    pub selected: u16,
}
struct Data {
    formats: BTreeMap<u16, Vec<u8>>,
    strings: BTreeMap<u16, String>,
    items: Vec<FormatItem>,
    enabled: BTreeMap<u16, bool>,
    checked: u16,
    memory: Option<Box<[u8]>>,
    open: bool,
    fail_open: bool,
    answer: bool,
    prompts: Vec<(String, String)>,
    invalidations: usize,
}
static DATA: Mutex<Option<Data>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Data) -> R) -> R {
    f(DATA.lock().unwrap().as_mut().unwrap())
}
pub fn start(strings: BTreeMap<u16, String>) {
    let formats = BTreeMap::from([
        (
            TEXT,
            b"Scratch text only.\r\nOne\tTwo\r\nNo real clipboard data.\0".to_vec(),
        ),
        (OEM, b"Scratch OEM text.\r\nAlternate format.\0".to_vec()),
        (CUSTOM, vec![4, 3, 2, 0]),
    ]);
    *DATA.lock().unwrap() = Some(Data {
        formats,
        strings,
        items: vec![],
        enabled: BTreeMap::new(),
        checked: AUTO,
        memory: None,
        open: false,
        fail_open: false,
        answer: false,
        prompts: vec![],
        invalidations: 0,
    });
    unsafe {
        CurSelFormat = AUTO;
        hDispMenu = 0;
        UpdateCBMenu(1);
    }
}
pub fn snapshot() -> Snapshot {
    with(|s| Snapshot {
        items: s.items.clone(),
        enabled: s.enabled.clone(),
        checked: s.checked,
        format_count: s.formats.len(),
        prompts: s.prompts.clone(),
        invalidations: s.invalidations,
        selected: unsafe { CurSelFormat },
    })
}
pub fn choose(id: u16) -> bool {
    if id != AUTO && !with(|s| s.items.iter().any(|v| v.id == id && v.flags & 1 == 0)) {
        return false;
    }
    unsafe {
        CurSelFormat = id;
        UpdateCBMenu(1);
    }
    true
}
pub fn best(id: u16) -> u16 {
    unsafe { GetBestFormat(id) }
}
pub fn clear(yes: bool, fail: bool) -> bool {
    with(|s| {
        s.answer = yes;
        s.fail_open = fail;
    });
    let r = unsafe { ClearClipboard(1) } != 0;
    with(|s| s.fail_open = false);
    unsafe {
        UpdateCBMenu(1);
    }
    r
}
pub fn lines(width: u16) -> Vec<String> {
    let best = best(unsafe { CurSelFormat });
    let Some(data) = with(|s| s.formats.get(&best).cloned()) else {
        return vec![];
    };
    if !matches!(best, TEXT | OEM) {
        return vec![];
    }
    let mut lines = Vec::new();
    let mut offset = 0usize;
    while offset < data.len() && data[offset] != 0 && lines.len() < 100 {
        let mut buf = [0u8; 200];
        let r = unsafe {
            CchLine(
                1,
                buf.as_mut_ptr().cast(),
                data.as_ptr().add(offset).cast(),
                200,
                width.max(12),
            )
        } as u32;
        let used = (r & 0xffff) as usize;
        let out = (r >> 16) as usize;
        if used == 0 || out > 200 || offset + used > data.len() {
            break;
        }
        lines.push(String::from_utf8_lossy(&buf[..out]).into_owned());
        offset += used;
    }
    lines
}
pub fn remove_fixture(id: u16) {
    with(|s| {
        s.formats.remove(&id);
    });
    unsafe {
        UpdateCBMenu(1);
    }
}
fn copy(dst: *mut c_char, max: i32, bytes: &[u8]) -> i32 {
    if dst.is_null() || max < 1 {
        return 0;
    }
    let n = bytes
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(bytes.len())
        .min((max - 1) as usize);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast(), n);
        *dst.add(n) = 0;
    }
    n as i32
}
#[no_mangle]
extern "C" fn GetTextExtent(_: u16, _: *mut c_char, count: i32) -> u32 {
    (count.max(0) as u32 * 6) & 0xffff
}
#[no_mangle]
extern "C" fn IsClipboardFormatAvailable(f: u16) -> i32 {
    with(|s| i32::from(s.formats.contains_key(&f)))
}
#[no_mangle]
extern "C" fn CountClipboardFormats() -> i32 {
    with(|s| s.formats.len() as i32)
}
#[no_mangle]
extern "C" fn LoadString(_: u16, id: u16, dst: *mut c_char, max: i32) -> i32 {
    with(|s| {
        copy(
            dst,
            max,
            s.strings.get(&id).map(|t| t.as_bytes()).unwrap_or(b""),
        )
    })
}
#[no_mangle]
extern "C" fn MessageBox(_: u16, msg: *mut c_char, title: *mut c_char, flags: u16) -> i32 {
    let (msg, title) = unsafe {
        (
            CStr::from_ptr(msg).to_string_lossy().into_owned(),
            CStr::from_ptr(title).to_string_lossy().into_owned(),
        )
    };
    with(|s| {
        s.prompts.push((title, msg));
        if flags & 4 != 0 {
            if s.answer {
                6
            } else {
                7
            }
        } else {
            1
        }
    })
}
#[no_mangle]
extern "C" fn OpenClipboard(_: u16) -> i32 {
    with(|s| {
        if s.fail_open || s.open {
            0
        } else {
            s.open = true;
            1
        }
    })
}
#[no_mangle]
extern "C" fn EmptyClipboard() -> i32 {
    with(|s| {
        if !s.open {
            return 0;
        }
        s.formats.clear();
        1
    })
}
#[no_mangle]
extern "C" fn CloseClipboard() -> i32 {
    with(|s| {
        if !s.open {
            return 0;
        }
        s.open = false;
        1
    })
}
#[no_mangle]
extern "C" fn InvalidateRect(_: u16, _: *mut c_void, _: i32) -> i32 {
    with(|s| s.invalidations += 1);
    1
}
#[no_mangle]
extern "C" fn GlobalAlloc(_: u16, n: i32) -> u16 {
    with(|s| {
        if !(1..=256).contains(&n) || s.memory.is_some() {
            0
        } else {
            s.memory = Some(vec![0; n as usize].into_boxed_slice());
            1
        }
    })
}
#[no_mangle]
extern "C" fn GlobalLock(id: u16) -> *mut c_char {
    with(|s| {
        if id == 1 {
            s.memory
                .as_mut()
                .map(|b| b.as_mut_ptr().cast())
                .unwrap_or(std::ptr::null_mut())
        } else {
            std::ptr::null_mut()
        }
    })
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: u16) -> i32 {
    1
}
#[no_mangle]
extern "C" fn GlobalFree(_: u16) -> u16 {
    with(|s| s.memory = None);
    0
}
#[no_mangle]
extern "C" fn SendOwnerMessage(_: i32, _: u16, _: i32) {}
#[no_mangle]
extern "C" fn GetClipboardFormatName(_: i32, dst: *mut c_char, max: i32) -> i32 {
    copy(dst, max, b"Scratch binary")
}
#[no_mangle]
extern "C" fn lstrcpy(dst: *mut c_char, src: *mut c_char) -> *mut c_char {
    unsafe {
        for i in 0..40 {
            let v = *src.add(i);
            *dst.add(i) = v;
            if v == 0 {
                break;
            }
        }
    }
    dst
}
#[no_mangle]
extern "C" fn EnableMenuItem(_: u16, id: u16, flags: u16) -> u16 {
    with(|s| {
        s.enabled.insert(id, flags & 1 == 0);
    });
    0
}
#[no_mangle]
extern "C" fn GetSubMenu(_: u16, _: i32) -> u16 {
    2
}
#[no_mangle]
extern "C" fn GetMenu(_: u16) -> u16 {
    1
}
#[no_mangle]
extern "C" fn GetMenuItemCount(_: u16) -> i32 {
    with(|s| 2 + s.items.len() as i32)
}
#[no_mangle]
extern "C" fn ChangeMenu(_: u16, _: u16, name: *mut c_char, id: u16, flags: u16) -> i32 {
    with(|s| {
        if flags & 0x200 != 0 {
            if !s.items.is_empty() {
                s.items.remove(0);
            }
            return 1;
        }
        if flags & 0x100 != 0 && !name.is_null() {
            let text = unsafe { CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned();
            s.items.push(FormatItem {
                id,
                name: text,
                flags,
            });
            if flags & 8 != 0 {
                s.checked = id;
            }
        }
        1
    })
}
#[no_mangle]
extern "C" fn EnumClipboardFormats(prev: u16) -> u16 {
    with(|s| {
        if s.open {
            s.formats.keys().find(|&&v| v > prev).copied().unwrap_or(0)
        } else {
            0
        }
    })
}
#[no_mangle]
extern "C" fn CheckMenuItem(_: u16, id: u16, flags: u16) -> u16 {
    with(|s| {
        if flags & 8 != 0 {
            s.checked = id
        }
    });
    0
}
#[no_mangle]
extern "C" fn DrawMenuBar(_: u16) -> i32 {
    1
}
