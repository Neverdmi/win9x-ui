//! Local Win16 keyboard dialog host. Settings are confined to the applet model.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, c_void},
};
use win31_linux::abi::Defines;

pub const WM_INITDIALOG: u16 = 0x110;
pub const WM_COMMAND: u16 = 0x111;
pub const WM_HSCROLL: u16 = 0x114;
pub const IDOK: u16 = 1;
pub const IDCANCEL: u16 = 2;
pub const SB_LINEUP: u16 = 0;
pub const SB_LINEDOWN: u16 = 1;
pub const SB_PAGEUP: u16 = 2;
pub const SB_PAGEDOWN: u16 = 3;
pub const SB_THUMBPOSITION: u16 = 4;
pub const SB_TOP: u16 = 6;
pub const SB_BOTTOM: u16 = 7;
pub const SB_ENDSCROLL: u16 = 8;
const GET_SPEED: u16 = 10;
const SET_SPEED: u16 = 11;
const GET_DELAY: u16 = 22;
const SET_DELAY: u16 = 23;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub speed: u16,
    pub delay: u16,
}
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub speed: u16,
    pub delay: u16,
    pub edit: u16,
    pub help: u16,
}
impl Ids {
    pub fn read(defs: &Defines) -> Option<Self> {
        Some(Self {
            speed: defs.resolve("KSPEED_SCROLL")?,
            delay: defs.resolve("KDELAY_SCROLL")?,
            edit: defs.resolve("KSPEED_EDIT")?,
            help: defs.resolve("IDD_HELP")?,
        })
    }
}
#[derive(Clone, Debug, Default)]
pub struct Scroll {
    pub min: i32,
    pub max: i32,
    pub position: i32,
}
#[derive(Clone, Debug)]
pub struct Host {
    pub ids: Ids,
    pub initial: Settings,
    pub live: Settings,
    pub persisted: Settings,
    pub scroll: BTreeMap<u16, Scroll>,
    pub text: String,
    pub closed: bool,
    pub help: u32,
    pub notifications: u32,
    pub unavailable_message: bool,
    pub available: bool,
    pub errors: Vec<String>,
    pub busy: bool,
}
thread_local! { static HOST: RefCell<Option<Host>> = const { RefCell::new(None) }; }
fn host<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(|h| f(h.as_mut().expect("valid initialized host")))
}

#[no_mangle]
pub static mut wHelpMessage: u16 = 0xc180;
#[no_mangle]
pub static mut hInst: u16 = 1;
#[no_mangle]
pub static mut szCtlPanel: [c_char; 30] = [0; 30];
#[no_mangle]
pub static mut szNull: [c_char; 1] = [0];

extern "C" {
    fn KeyboardDlg(hwnd: u16, msg: u16, wparam: u16, lparam: i32) -> i32;
}
pub fn init(ids: Ids, initial: Settings, available: bool) -> Host {
    assert!(initial.speed <= 31 && initial.delay <= 3);
    HOST.with_borrow_mut(|h| {
        *h = Some(Host {
            ids,
            initial,
            live: initial,
            persisted: initial,
            scroll: BTreeMap::new(),
            text: String::new(),
            closed: false,
            help: 0,
            notifications: 0,
            unavailable_message: false,
            available,
            errors: Vec::new(),
            busy: false,
        })
    });
    dispatch(WM_INITDIALOG, 0, 0)
}
fn dispatch(msg: u16, wparam: u16, lparam: i32) -> Host {
    if !snapshot().closed {
        unsafe {
            KeyboardDlg(1, msg, wparam, lparam);
        }
    }
    snapshot()
}
pub fn snapshot() -> Host {
    host(|h| h.clone())
}
pub fn edit_text(new_text: String) {
    host(|h| {
        if new_text.len() <= 120 && !h.closed {
            h.text = new_text;
        }
    });
}
pub fn scroll(id: u16, verb: u16, pos: u16) -> Result<Host, String> {
    let h = snapshot();
    let r = h.scroll.get(&id).ok_or("invalid scroll id")?;
    if h.closed
        || !(matches!(
            verb,
            SB_LINEUP
                | SB_LINEDOWN
                | SB_PAGEUP
                | SB_PAGEDOWN
                | SB_THUMBPOSITION
                | SB_TOP
                | SB_BOTTOM
                | SB_ENDSCROLL
        ))
        || (verb == SB_THUMBPOSITION && (i32::from(pos) < r.min || i32::from(pos) > r.max))
    {
        return Err("invalid scroll action".into());
    }
    Ok(dispatch(
        WM_HSCROLL,
        verb,
        ((u32::from(id) << 16) | u32::from(pos)) as i32,
    ))
}
pub fn command(id: u16) -> Result<Host, String> {
    let h = snapshot();
    if h.closed || (id != IDOK && id != IDCANCEL && id != h.ids.help) {
        return Err("invalid keyboard applet command".into());
    }
    Ok(dispatch(WM_COMMAND, id, 0))
}

#[no_mangle]
pub extern "C" fn HourGlass(v: i32) {
    host(|h| h.busy = v != 0);
}
#[no_mangle]
pub extern "C" fn LoadString(_: u16, _: u16, out: *mut c_char, len: i32) -> i32 {
    let msg = b"Keyboard repeat unavailable\0";
    if out.is_null() || len < msg.len() as i32 {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(msg.as_ptr().cast(), out, msg.len());
    }
    (msg.len() - 1) as i32
}
#[no_mangle]
pub extern "C" fn ErrMemDlg(_: u16) {
    host(|h| h.errors.push("out of memory report".into()));
}
#[no_mangle]
pub extern "C" fn MessageBox(_: u16, _: *const c_char, _: *const c_char, _: u16) -> i32 {
    host(|h| h.unavailable_message = true);
    1
}
#[no_mangle]
pub extern "C" fn SystemParametersInfo(
    action: u16,
    param: u16,
    data: *mut c_void,
    save: i32,
) -> i32 {
    host(|h| match action {
        GET_SPEED | GET_DELAY if !data.is_null() => {
            let v = if action == GET_SPEED {
                h.live.speed
            } else {
                h.live.delay
            };
            unsafe {
                data.cast::<u16>().write(v);
            }
            1
        }
        SET_SPEED if param <= 31 => {
            h.live.speed = param;
            if save != 0 {
                h.persisted.speed = param;
            }
            1
        }
        SET_DELAY if param <= 3 => {
            h.live.delay = param;
            if save != 0 {
                h.persisted.delay = param;
            }
            1
        }
        _ => {
            h.errors.push(format!("invalid SPI {action} {param}"));
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn SetScrollRange(id: u16, _: i32, min: i32, max: i32, _: i32) {
    host(|h| {
        if min <= max {
            h.scroll.insert(
                id,
                Scroll {
                    min,
                    max,
                    position: min,
                },
            );
        } else {
            h.errors.push("invalid scroll range".into());
        }
    });
}
#[no_mangle]
pub extern "C" fn SetScrollPos(id: u16, _: i32, pos: i32, _: i32) -> i32 {
    host(|h| {
        if let Some(r) = h.scroll.get_mut(&id) {
            if pos >= r.min && pos <= r.max {
                std::mem::replace(&mut r.position, pos)
            } else {
                h.errors.push("invalid scroll position".into());
                0
            }
        } else {
            h.errors.push("unknown scroll".into());
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn GetDlgItem(_: u16, id: i32) -> u16 {
    id.try_into().unwrap_or_default()
}
#[no_mangle]
pub extern "C" fn SetDlgItemText(_: u16, id: i32, text: *const c_char) {
    host(|h| {
        if i32::from(h.ids.edit) == id && !text.is_null() && unsafe { *text } == 0 {
            h.text.clear();
        } else {
            h.errors.push("unexpected text request".into());
        }
    })
}
#[no_mangle]
pub extern "C" fn SendWinIniChange(_: i16) {
    host(|h| h.notifications += 1);
}
#[no_mangle]
pub extern "C" fn EndDialog(_: u16, _: i32) -> i32 {
    host(|h| h.closed = true);
    1
}
#[no_mangle]
pub extern "C" fn CPHelp(_: u16) {
    host(|h| h.help += 1);
}
#[no_mangle]
pub extern "C" fn GetModuleHandle(_: *const c_char) -> u16 {
    host(|h| u16::from(h.available))
}
#[no_mangle]
pub extern "C" fn GetProcAddress(module: u16, _: *const c_char) -> *mut c_void {
    if module == 1 {
        std::ptr::dangling_mut::<u8>().cast()
    } else {
        std::ptr::null_mut()
    }
}

pub fn proof(ids: Ids) -> Result<(), String> {
    let initial = Settings {
        speed: 10,
        delay: 2,
    };
    let mut h = init(ids, initial, true);
    if h.scroll[&ids.speed].position != 10 || h.scroll[&ids.delay].position != 1 || h.closed {
        return Err(format!("init: {h:?}"));
    }
    edit_text("local test".into());
    h = scroll(ids.speed, SB_PAGEUP, 0)?;
    if h.scroll[&ids.speed].position != 2 {
        return Err(format!("page up: {h:?}"));
    }
    h = scroll(ids.speed, SB_BOTTOM, 0)?;
    if h.scroll[&ids.speed].position != 31 {
        return Err(format!("bottom: {h:?}"));
    }
    h = scroll(ids.speed, SB_TOP, 0)?;
    if h.scroll[&ids.speed].position != 0 {
        return Err(format!("top: {h:?}"));
    }
    h = scroll(ids.speed, SB_LINEUP, 0)?;
    if h.scroll[&ids.speed].position != 0 {
        return Err(format!("clamp: {h:?}"));
    }
    scroll(ids.speed, SB_THUMBPOSITION, 25)?;
    h = scroll(ids.speed, SB_ENDSCROLL, 0)?;
    if h.live.speed != 25 || h.persisted != initial || !h.text.is_empty() {
        return Err(format!("preview: {h:?}"));
    }
    scroll(ids.delay, SB_THUMBPOSITION, 3)?;
    h = scroll(ids.delay, SB_ENDSCROLL, 0)?;
    if h.live.delay != 0 {
        return Err(format!("delay: {h:?}"));
    }
    h = command(ids.help)?;
    if h.help != 1 {
        return Err(format!("help: {h:?}"));
    }
    h = command(IDCANCEL)?;
    if h.live != initial || h.persisted != initial || !h.closed || !h.errors.is_empty() || h.busy {
        return Err(format!("cancel: {h:?}"));
    }
    init(ids, initial, true);
    scroll(ids.speed, SB_THUMBPOSITION, 17)?;
    scroll(ids.delay, SB_THUMBPOSITION, 2)?;
    h = command(IDOK)?;
    if h.persisted
        != (Settings {
            speed: 17,
            delay: 1,
        })
        || h.persisted != h.live
        || h.notifications != 1
        || !h.closed
        || !h.errors.is_empty()
        || h.busy
    {
        return Err(format!("commit: {h:?}"));
    }
    h = init(ids, initial, false);
    if !h.closed || !h.unavailable_message || h.busy || !h.errors.is_empty() {
        return Err(format!("unsupported: {h:?}"));
    }
    Ok(())
}
