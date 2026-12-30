//! Local recorder lifecycle host. A fixture records a fixed in-memory event
//! enumerator. There are no keyboard/mouse hooks, real input recording, OS
//! event injection, playback into windows, or global hotkeys.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{collections::BTreeMap, ffi::c_void, ptr, sync::Mutex};
#[repr(C)]
pub struct FileMacro {
    pub hotkey: u8,
    pub flags: u16,
    pub cchCode: u16,
}
#[repr(C)]
pub struct Macro {
    pub next: *mut Macro,
    pub code: u16,
    pub desc: u16,
    pub f: FileMacro,
    pub id: u8,
}
#[no_mangle]
pub static mut pmNew: *mut Macro = ptr::null_mut();
#[no_mangle]
pub static mut pmFirst: *mut Macro = ptr::null_mut();
#[no_mangle]
pub static mut bNotBanked: i32 = 1;
#[no_mangle]
pub static mut bRecording: i32 = 0;
#[no_mangle]
pub static mut bFileChanged: i32 = 0;
#[no_mangle]
pub static mut bMinimize: i32 = 0;
#[no_mangle]
pub static hWndRecorder: u16 = 1;
#[no_mangle]
pub static hWndList: u16 = 2;
#[no_mangle]
pub static hWndPrevActive: u16 = 0;
#[no_mangle]
pub static lpfnWndProc: Option<unsafe extern "C" fn()> = None;
#[no_mangle]
pub static mut wTimerID: u16 = 0;
#[no_mangle]
pub static MouseMode: u8 = 0;
#[no_mangle]
pub static mut pbID: u8 = 0;
extern "C" {
    fn RecordStart();
    fn RecordStop(keep: i32);
    fn PlayStart(m: *mut Macro, hotkey: i32);
    fn PlayStop();
    fn FreeMacroList();
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScratchEvent {
    Red,
    Green,
    Blue,
}
const FIXTURE: [ScratchEvent; 3] = [ScratchEvent::Red, ScratchEvent::Green, ScratchEvent::Blue];
#[derive(Default)]
struct Data {
    mem: BTreeMap<u16, Box<[u64]>>,
    events: BTreeMap<u16, Vec<ScratchEvent>>,
    pending: Option<u16>,
    play_log: Vec<ScratchEvent>,
    errors: Vec<u16>,
    header_valid: bool,
    allocation_failure: bool,
    stop_failure: bool,
    playing: bool,
}
static DATA: Mutex<Option<Data>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Data) -> R) -> R {
    f(DATA.lock().unwrap().as_mut().unwrap())
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroInfo {
    pub id: u8,
    pub flags: u16,
    pub count: usize,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub recording: bool,
    pub changed: bool,
    pub timer: bool,
    pub macros: Vec<MacroInfo>,
    pub playback: Vec<ScratchEvent>,
    pub playing: bool,
    pub errors: Vec<u16>,
    pub header_valid: bool,
}
pub fn prime() {
    *DATA.lock().unwrap() = Some(Data::default());
}
pub fn snapshot() -> Snapshot {
    unsafe {
        let mut list = Vec::new();
        let mut m = pmFirst;
        while !m.is_null() && list.len() < 16 {
            let count = with(|s| s.events.get(&(*m).code).map(|v| v.len()).unwrap_or(0));
            list.push(MacroInfo {
                id: (*m).id,
                flags: (*m).f.flags,
                count,
            });
            m = (*m).next;
        }
        with(|s| Snapshot {
            recording: bRecording != 0,
            changed: bFileChanged != 0,
            timer: wTimerID != 0,
            macros: list,
            playback: s.play_log.clone(),
            playing: s.playing,
            errors: s.errors.clone(),
            header_valid: s.header_valid,
        })
    }
}
pub fn begin() -> bool {
    unsafe {
        if bRecording != 0 || snapshot().macros.len() >= 16 {
            return false;
        }
        pmNew = Box::into_raw(Box::new(Macro {
            next: ptr::null_mut(),
            code: 0,
            desc: 0,
            f: FileMacro {
                hotkey: 0,
                flags: 0x10,
                cchCode: 0,
            },
            id: 0,
        }));
        RecordStart();
        if bRecording == 0 {
            drop(Box::from_raw(pmNew));
            pmNew = ptr::null_mut();
            return false;
        }
        true
    }
}
pub fn end(keep: bool) {
    unsafe {
        RecordStop(i32::from(keep));
    }
}
pub fn play(index: usize) -> bool {
    unsafe {
        if bRecording != 0 {
            return false;
        }
        let mut m = pmFirst;
        for _ in 0..index {
            if m.is_null() {
                return false;
            }
            m = (*m).next;
        }
        if m.is_null() {
            return false;
        }
        PlayStart(m, 0);
        true
    }
}
pub fn stop() {
    unsafe {
        PlayStop();
    }
}
pub fn new_file() {
    unsafe {
        if bRecording != 0 {
            RecordStop(0);
        }
        PlayStop();
        FreeMacroList();
        bFileChanged = 0;
        pbID = 0;
    }
}
pub fn fail_allocate(flag: bool) {
    with(|s| s.allocation_failure = flag);
}
pub fn fail_stop(flag: bool) {
    with(|s| s.stop_failure = flag);
}
#[no_mangle]
extern "C" fn GlobalAlloc(_: u16, n: i64) -> u16 {
    with(|s| {
        if s.allocation_failure || !(1..=8192).contains(&n) {
            return 0;
        }
        let Some(h) = (1..=64).find(|h| !s.mem.contains_key(h)) else {
            return 0;
        };
        s.mem
            .insert(h, vec![0; (n as usize + 7) / 8].into_boxed_slice());
        h
    })
}
#[no_mangle]
extern "C" fn GlobalLock(h: u16) -> *mut c_void {
    with(|s| {
        s.mem
            .get_mut(&h)
            .map(|b| b.as_mut_ptr().cast())
            .unwrap_or(ptr::null_mut())
    })
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: u16) -> i32 {
    1
}
#[no_mangle]
extern "C" fn GlobalFree(h: u16) -> u16 {
    with(|s| {
        s.mem.remove(&h);
        s.events.remove(&h);
    });
    0
}
#[no_mangle]
extern "C" fn ErrMsg(_: u16, id: u16) {
    with(|s| s.errors.push(id))
}
#[no_mangle]
extern "C" fn GetKeyState(k: i32) -> i32 {
    if k == 0x14 {
        1
    } else {
        0
    }
} // synthetic Caps Lock, never actual keyboard
#[no_mangle]
extern "C" fn StartRecord(h: u16, _: i32, flags: u16) {
    with(|s| {
        s.header_valid = s
            .mem
            .get(&h)
            .is_some_and(|b| (b[0] & 0xffff) == u64::from(flags));
        s.pending = Some(h);
        s.events.insert(h, FIXTURE.to_vec());
    });
}
#[no_mangle]
extern "C" fn StopRecord(m: *mut Macro, keep: i32) -> i32 {
    with(|s| {
        let Some(h) = s.pending.take() else {
            return 0;
        };
        if m.is_null() || keep == 0 || s.stop_failure {
            s.mem.remove(&h);
            s.events.remove(&h);
            return if s.stop_failure { 2000 } else { 0 };
        }
        unsafe {
            (*m).code = h;
            (*m).f.cchCode = 3;
        }
        0
    })
}
#[no_mangle]
extern "C" fn StartPlayback(h: u16, _: u8) -> i32 {
    with(|s| {
        if let Some(v) = s.events.get(&h) {
            s.play_log = v.clone();
            s.playing = true;
            0
        } else {
            2011
        }
    })
}
#[no_mangle]
extern "C" fn StopPlayback(_: i32, _: i32) {
    with(|s| s.playing = false)
}
#[no_mangle]
extern "C" fn SetTimer(_: u16, _: u16, _: u16, _: Option<unsafe extern "C" fn()>) -> u16 {
    1
}
#[no_mangle]
extern "C" fn KillTimer(_: u16, _: u16) -> i32 {
    1
}
#[no_mangle]
extern "C" fn FlashWindow(_: u16, _: i32) -> i32 {
    1
}
#[no_mangle]
extern "C" fn FreeMacro(m: *mut Macro, _: i32) {
    unsafe {
        if !m.is_null() {
            let m = Box::from_raw(m);
            GlobalFree(m.code);
            GlobalFree(m.desc);
        }
    }
}
#[no_mangle]
extern "C" fn PostMessage(_: u16, msg: u16, id: u16, _: i64) -> i32 {
    if msg == 0x432 {
        with(|s| s.errors.push(id));
    }
    1
}
#[no_mangle]
extern "C" fn lmemcpy(dst: *mut c_void, src: *mut c_void, n: i32) {
    if n > 0 && n <= 8192 && !dst.is_null() && !src.is_null() {
        unsafe {
            ptr::copy(src.cast::<u8>(), dst.cast(), n as usize);
        }
    }
}
#[no_mangle]
extern "C" fn AddHotKey(_: u8, _: u16, _: u8) -> i32 {
    0
} // deliberately not registered
#[no_mangle]
extern "C" fn LoadMacroList() {}
#[no_mangle]
extern "C" fn SendMessage(_: u16, msg: u16, _: u16, _: i64) -> i64 {
    if msg == 0x40b {
        snapshot().macros.len() as i64
    } else {
        0
    }
}
#[no_mangle]
extern "C" fn LoadMacro(m: *mut Macro) -> i32 {
    unsafe {
        if !m.is_null() && with(|s| s.events.contains_key(&(*m).code)) {
            0
        } else {
            2011
        }
    }
}
#[no_mangle]
extern "C" fn GetActiveWindow() -> u16 {
    0
}
#[no_mangle]
extern "C" fn IsWindow(_: u16) -> i32 {
    0
}
#[no_mangle]
extern "C" fn IsIconic(_: u16) -> i32 {
    0
}
#[no_mangle]
extern "C" fn GetWindowLong(_: u16, _: i32) -> i64 {
    0
}
#[no_mangle]
extern "C" fn SetActiveWindow(_: u16) -> u16 {
    0
} // never changes real focus
#[no_mangle]
extern "C" fn ShowWindow(_: u16, _: i32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn ReleaseCode(_: *mut Macro) {}
#[no_mangle]
extern "C" fn EnableWindow(_: u16, _: i32) -> i32 {
    1
}
#[no_mangle]
extern "C" fn GetFocus() -> u16 {
    0
}
#[no_mangle]
extern "C" fn SetFocus(_: u16) -> u16 {
    0
}
