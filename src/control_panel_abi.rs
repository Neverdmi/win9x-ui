//! Native-width ABI adapter for the locally compiled original CPL dispatcher.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr},
};
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct CplInfo {
    pub icon: i32,
    pub name: i32,
    pub info: i32,
    pub data: isize,
}
#[repr(C)]
struct NewInfo {
    size: u32,
    flags: u32,
    help_context: u32,
    data: isize,
    icon: u16,
    name: [c_char; 32],
    info: [c_char; 64],
    help: [c_char; 128],
}
impl Default for NewInfo {
    fn default() -> Self {
        Self {
            size: 0,
            flags: 0,
            help_context: 0,
            data: 0,
            icon: 0,
            name: [0; 32],
            info: [0; 64],
            help: [0; 128],
        }
    }
}
#[derive(Debug, Clone)]
pub struct Applet {
    pub id: CplInfo,
    pub name: String,
    pub info: String,
    pub help_context: u32,
    pub help_file: String,
}
#[derive(Debug)]
struct Host {
    strings: BTreeMap<u16, String>,
    network: bool,
    started: u32,
    stopped: u32,
    run: Vec<i32>,
    mouse_queries: u32,
    disallowed: u32,
}
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn use_host<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(|h| f(h.as_mut().expect("active CPL host")))
}
const INIT: u16 = 1;
const COUNT: u16 = 2;
const INQUIRE: u16 = 3;
const DBLCLK: u16 = 5;
const EXIT: u16 = 7;
const NEW_INQUIRE: u16 = 8;
#[no_mangle]
pub static mut hInst: u16 = 1;
#[no_mangle]
pub static mut hSetup: u16 = 0;
#[no_mangle]
pub static mut hAutoInstall: u16 = 0;
#[no_mangle]
pub static mut dwContext: u32 = 0;
#[no_mangle]
pub static mut fDoUpgrade: i32 = 0;
#[no_mangle]
pub static mut fSpoolerCalling: i32 = 0;
#[no_mangle]
pub static mut lpfnMouse: *mut c_void = std::ptr::null_mut();
#[no_mangle]
pub static mut szSetupDir: [c_char; 158] = [0; 158];
#[no_mangle]
pub static mut szNull: [c_char; 1] = [0];
extern "C" {
    fn CplApplet(hwnd: u16, msg: u16, p1: isize, p2: isize) -> isize;
}
fn cpl(msg: u16, p1: isize, p2: isize) -> isize {
    unsafe { CplApplet(1, msg, p1, p2) }
}
fn from_c_array(s: &[c_char]) -> String {
    s.iter()
        .take_while(|&&x| x != 0)
        .map(|&x| char::from(x as u8))
        .collect()
}
pub struct Session {
    pub entries: Vec<Applet>,
}
impl Session {
    // The original table contains process-local mutable globals. One session
    // per process; the host invokes only bounded validated applet messages.
    pub fn open(strings: BTreeMap<u16, String>, network: bool) -> Result<Self, String> {
        HOST.with_borrow_mut(|h| {
            *h = Some(Host {
                strings,
                network,
                started: 0,
                stopped: 0,
                run: Vec::new(),
                mouse_queries: 0,
                disallowed: 0,
            })
        });
        if cpl(INIT, 0, 0) != 1 {
            return Err("original CPL_INIT rejected host".into());
        }
        let result = (|| {
            let n = cpl(COUNT, 0, 0);
            if !(1..=128).contains(&n) {
                return Err("invalid applet count".into());
            }
            let mut entries = Vec::new();
            for i in 0..n {
                let mut info = CplInfo::default();
                let mut fresh = NewInfo::default();
                if cpl(INQUIRE, i, (&mut info as *mut CplInfo) as isize) != 1
                    || cpl(NEW_INQUIRE, i, (&mut fresh as *mut NewInfo) as isize) != 1
                {
                    return Err("original inquire failed".into());
                }
                if fresh.size as usize != std::mem::size_of::<NewInfo>()
                    || i32::from(fresh.icon) != info.icon
                    || fresh.data != info.data
                {
                    return Err("mismatched CPL_INFO fields".into());
                }
                let name = from_c_array(&fresh.name);
                let desc = from_c_array(&fresh.info);
                if name.is_empty() || desc.is_empty() {
                    return Err("missing original resource label".into());
                }
                entries.push(Applet {
                    id: info,
                    name,
                    info: desc,
                    help_context: fresh.help_context,
                    help_file: from_c_array(&fresh.help),
                });
            }
            Ok(Self { entries })
        })();
        if result.is_err() {
            cpl(EXIT, 0, 0);
        }
        result
    }
    pub fn launch(&self, index: usize) -> Result<i32, String> {
        let item = self.entries.get(index).ok_or("index out of bounds")?;
        let len = use_host(|h| h.run.len());
        cpl(DBLCLK, index as isize, item.id.data);
        use_host(|h| {
            if h.run.len() == len + 1 && isize::try_from(h.run[len]).ok() == Some(item.id.data) {
                Ok(h.run[len])
            } else {
                Err("original dispatcher produced unexpected route".into())
            }
        })
    }
    pub fn finish(self) -> Result<(), String> {
        for i in 0..self.entries.len() {
            cpl(6, i as isize, self.entries[i].id.data);
        }
        cpl(EXIT, 0, 0);
        use_host(|h| {
            if h.started == 1 && h.stopped == 1 && h.mouse_queries == 1 && h.disallowed == 0 {
                Ok(())
            } else {
                Err(format!("lifecycle error {h:?}"))
            }
        })
    }
}
#[no_mangle]
pub extern "C" fn InitControlPanel(_: u16) -> i32 {
    use_host(|h| h.started += 1);
    1
}
#[no_mangle]
pub extern "C" fn TermControlPanel() {
    use_host(|h| h.stopped += 1);
}
#[no_mangle]
pub extern "C" fn WNetGetCaps(_: u16) -> u32 {
    use_host(|h| u32::from(h.network))
}
#[no_mangle]
pub extern "C" fn LoadIcon(_: u16, resource: *const c_char) -> u16 {
    u16::try_from(resource as usize).unwrap_or_default()
}
#[no_mangle]
pub extern "C" fn LoadString(_: u16, id: i32, dest: *mut c_char, len: i32) -> i32 {
    if len <= 0 || len > 4096 || dest.is_null() {
        return 0;
    }
    use_host(|h| {
        let Some(s) = u16::try_from(id).ok().and_then(|n| h.strings.get(&n)) else {
            return 0;
        };
        let b = s
            .chars()
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .take((len - 1) as usize)
            .collect::<Vec<_>>();
        unsafe {
            std::ptr::copy_nonoverlapping(b.as_ptr().cast(), dest, b.len());
            dest.add(b.len()).write(0);
        }
        b.len() as i32
    })
}
#[no_mangle]
pub extern "C" fn lstrcpy(dest: *mut c_char, src: *const c_char) -> *mut c_char {
    if src.is_null() || dest.is_null() {
        return std::ptr::null_mut();
    }
    // Only called with the original static help path for NEW_INQUIRE.
    let bytes = unsafe { CStr::from_ptr(src) }.to_bytes_with_nul();
    if bytes.len() > 128 {
        use_host(|h| h.disallowed += 1);
        return std::ptr::null_mut();
    }
    unsafe {
        std::ptr::copy_nonoverlapping(src, dest, bytes.len());
    }
    dest
}
#[no_mangle]
pub extern "C" fn GetDriverStuff(_: *const c_char, _: *mut c_void) -> *mut c_void {
    use_host(|h| h.mouse_queries += 1);
    std::ptr::null_mut()
}
#[no_mangle]
pub extern "C" fn RunApplet(_: u16, child: i32) {
    use_host(|h| h.run.push(child));
}
#[no_mangle]
pub extern "C" fn GlobalLock(_: u16) -> *mut c_void {
    use_host(|h| h.disallowed += 1);
    std::ptr::null_mut()
}
#[no_mangle]
pub extern "C" fn GlobalUnlock(_: u16) -> i32 {
    use_host(|h| h.disallowed += 1);
    0
}
#[no_mangle]
pub extern "C" fn DoNetworkConnects(_: u16, _: *mut c_char) {
    use_host(|h| h.disallowed += 1);
}
