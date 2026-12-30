//! Local host ABI for the separately compiled original Taskman routines.
//! Each process hosts one original dialog instance.
#![allow(non_snake_case)]

use std::ffi::{c_char, CStr};
use std::sync::Mutex;
use win31_linux::abi::Defines;

pub const DIALOG: u16 = 1;
const LISTBOX: u16 = 2;
const DESKTOP: u16 = 3;
pub const WM_INITDIALOG: u16 = 0x0110;
pub const WM_COMMAND: u16 = 0x0111;
pub const WM_CLOSE: u16 = 0x0010;
pub const WM_ACTIVATEAPP: u16 = 0x001c;
const LB_ADDSTRING: u16 = 0x0401;
const LB_SETCURSEL: u16 = 0x0407;
const LB_GETCURSEL: u16 = 0x0409;
const LB_GETITEMDATA: u16 = 0x041a;
const LB_SETITEMDATA: u16 = 0x041b;
pub const DOUBLE_CLICK: i32 = 2 << 16;

#[derive(Debug, Clone)]
pub struct Ids {
    pub list: u16,
    pub end: u16,
    pub cascade: u16,
    pub tile: u16,
    pub icons: u16,
}
impl Ids {
    pub fn read(defs: &Defines) -> Option<Self> {
        Some(Self {
            list: defs.resolve("IDD_TASKLISTBOX")?,
            end: defs.resolve("IDD_TERMINATE")?,
            cascade: defs.resolve("IDD_CASCADE")?,
            tile: defs.resolve("IDD_TILE")?,
            icons: defs.resolve("IDD_ARRANGEICONS")?,
        })
    }
}
#[derive(Debug, Clone)]
pub struct Window {
    pub handle: u16,
    pub xid: u32,
    pub title: String,
    pub owner: u16,
    pub visible: bool,
    pub valid: bool,
    pub disabled: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Focus(u16),
    Close(u16),
    Cascade,
    Tile { horizontal: bool },
    ArrangeIcons,
    Beep,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub window: u16,
}
#[repr(C)]
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[derive(Debug)]
pub struct Host {
    pub ids: Ids,
    pub windows: Vec<Window>,
    pub entries: Vec<Entry>,
    pub selection: Option<usize>,
    pub dialog: Rect,
    pub screen: (i32, i32),
    pub topmost: bool,
    pub hidden: bool,
    pub shift: bool,
    pub done: Option<bool>,
    pub actions: Vec<Action>,
    pub posted: Vec<(u16, u16, i32)>,
}
impl Host {
    pub fn new(ids: Ids, windows: Vec<Window>, dialog: Rect, screen: (i32, i32)) -> Self {
        Self {
            ids,
            windows,
            entries: Vec::new(),
            selection: None,
            dialog,
            screen,
            topmost: false,
            hidden: false,
            shift: false,
            done: None,
            actions: Vec::new(),
            posted: Vec::new(),
        }
    }
    fn record(&self, h: u16) -> Option<&Window> {
        self.windows.iter().find(|w| w.handle == h)
    }
}
static HOST: Mutex<Option<Host>> = Mutex::new(None);
extern "C" {
    fn TaskmanDlgProc(dialog: u16, msg: u16, wparam: u16, lparam: i32) -> i32;
}
pub fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    f(HOST.lock().unwrap().as_mut().expect("host initialized"))
}
pub fn start(host: Host) {
    *HOST.lock().unwrap() = Some(host);
    dispatch(WM_INITDIALOG, 0, 0);
}
pub fn dispatch(msg: u16, wp: u16, lp: i32) {
    unsafe {
        TaskmanDlgProc(DIALOG, msg, wp, lp);
    }
}
pub fn drain_posted() {
    let posted = with(|s| std::mem::take(&mut s.posted));
    for (msg, wp, lp) in posted {
        dispatch(msg, wp, lp);
    }
}

#[no_mangle]
extern "C" fn SendMessage(_: u16, msg: u16, wp: u16, lp: usize) -> isize {
    with(|h| match msg {
        LB_ADDSTRING if lp != 0 => {
            // The local C handler passes a bounded NUL-terminated title in
            // its own stack; the pointer is read synchronously only here.
            let text = unsafe { CStr::from_ptr(lp as *const c_char) }
                .to_string_lossy()
                .into_owned();
            h.entries.push(Entry { text, window: 0 });
            (h.entries.len() - 1) as isize
        }
        LB_SETITEMDATA => {
            if let Some(e) = h.entries.get_mut(wp as usize) {
                e.window = lp as u16;
                0
            } else {
                -1
            }
        }
        LB_SETCURSEL => {
            h.selection = (usize::from(wp) < h.entries.len()).then_some(usize::from(wp));
            h.selection.map(|v| v as isize).unwrap_or(-1)
        }
        LB_GETCURSEL => h.selection.map(|v| v as isize).unwrap_or(-1),
        LB_GETITEMDATA => h
            .entries
            .get(wp as usize)
            .map(|e| e.window as isize)
            .unwrap_or(-1),
        _ => -1,
    })
}
#[no_mangle]
extern "C" fn IsWindow(w: u16) -> i32 {
    with(|h| i32::from(h.record(w).is_some_and(|v| v.valid) || w == DIALOG))
}
#[no_mangle]
extern "C" fn GetLastActivePopup(w: u16) -> u16 {
    with(|h| {
        h.windows
            .iter()
            .rev()
            .find(|v| v.owner == w && v.visible && v.valid)
            .map(|v| v.handle)
            .unwrap_or(w)
    })
}
#[no_mangle]
extern "C" fn GetWindowLong(w: u16, _: i32) -> i32 {
    with(|h| {
        if h.record(w).is_some_and(|v| v.disabled) {
            0x0800_0000
        } else {
            0
        }
    })
}
#[no_mangle]
extern "C" fn SwitchToThisWindow(w: u16, _: i32) {
    with(|h| h.actions.push(Action::Focus(w)))
}
#[no_mangle]
extern "C" fn MessageBeep(_: u16) -> i32 {
    with(|h| h.actions.push(Action::Beep));
    1
}
#[no_mangle]
extern "C" fn GetDlgItem(_: u16, id: u16) -> u16 {
    with(|h| if id == h.ids.list { LISTBOX } else { 0 })
}
#[no_mangle]
extern "C" fn GetWindowRect(_: u16, target: *mut Rect) -> i32 {
    if target.is_null() {
        return 0;
    }
    unsafe {
        target.write(with(|h| h.dialog));
    }
    1
}
#[no_mangle]
extern "C" fn GetSystemMetrics(which: i32) -> i32 {
    with(|h| match which {
        0 => h.screen.0,
        1 => h.screen.1,
        4 => 20,
        _ => 0,
    })
}
#[no_mangle]
extern "C" fn MoveWindow(_: u16, x: i32, y: i32, w: i32, h: i32, _: i32) -> i32 {
    with(|s| {
        s.dialog = Rect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    });
    1
}
#[no_mangle]
extern "C" fn GetWindow(w: u16, which: u16) -> u16 {
    with(|h| match which {
        0 => h.windows.first().map(|v| v.handle).unwrap_or(0),
        2 => h
            .windows
            .iter()
            .position(|v| v.handle == w)
            .and_then(|i| h.windows.get(i + 1))
            .map(|v| v.handle)
            .unwrap_or(0),
        4 => h.record(w).map(|v| v.owner).unwrap_or(0),
        _ => 0,
    })
}
#[no_mangle]
extern "C" fn IsWindowVisible(w: u16) -> i32 {
    with(|h| i32::from(h.record(w).is_some_and(|v| v.visible && v.valid)))
}
#[no_mangle]
extern "C" fn GetWindowText(w: u16, dst: *mut c_char, max: i32) -> i32 {
    if dst.is_null() || max <= 0 {
        return 0;
    }
    with(|h| {
        let Some(v) = h.record(w) else {
            return 0;
        };
        let bytes = v.title.as_bytes();
        let limit = bytes
            .iter()
            .position(|b| *b == 0)
            .unwrap_or(bytes.len())
            .min((max - 1) as usize);
        let mut n = limit;
        while n > 0 && !v.title.is_char_boundary(n) {
            n -= 1;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst as *mut u8, n);
            dst.add(n).write(0);
        }
        n as i32
    })
}
#[no_mangle]
extern "C" fn SetWindowPos(_: u16, after: u16, _: i32, _: i32, _: i32, _: i32, _: u16) -> i32 {
    with(|h| h.topmost = after == u16::MAX);
    1
}
#[no_mangle]
extern "C" fn PostMessage(w: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    with(|h| {
        if w == DIALOG {
            h.posted.push((msg, wp, lp));
        } else if msg == WM_CLOSE {
            h.actions.push(Action::Close(w));
        }
    });
    1
}
#[no_mangle]
extern "C" fn EndDialog(_: u16, result: i32) -> i32 {
    with(|h| h.done = Some(result != 0));
    1
}
#[no_mangle]
extern "C" fn GetWindowTask(w: u16) -> u16 {
    w
}
#[no_mangle]
extern "C" fn IsWinoldapTask(_: u16) -> i32 {
    0
}
#[no_mangle]
extern "C" fn ShowWindow(_: u16, n: i32) -> i32 {
    with(|h| h.hidden = n == 0);
    1
}
#[no_mangle]
extern "C" fn GetDesktopWindow() -> u16 {
    DESKTOP
}
#[no_mangle]
extern "C" fn CascadeChildWindows(_: u16, _: u16) {
    with(|h| h.actions.push(Action::Cascade))
}
#[no_mangle]
extern "C" fn TileChildWindows(_: u16, flag: u16) {
    with(|h| {
        h.actions.push(Action::Tile {
            horizontal: flag == 1,
        })
    })
}
#[no_mangle]
extern "C" fn GetKeyState(_: i32) -> u16 {
    with(|h| if h.shift { 0x8000 } else { 0 })
}
#[no_mangle]
extern "C" fn ArrangeIconicWindows(_: u16) -> u16 {
    with(|h| h.actions.push(Action::ArrangeIcons));
    1
}
