//! Scratch queue bridge for the local original Print Manager routines.
//! No printer, file, network, or host spooler calls.
#![allow(non_snake_case, non_upper_case_globals)]
use std::ffi::{c_char, c_void};
use std::ptr;
#[repr(C)]
pub struct Server {
    portname: [u8; 80],
    remotename: *mut c_char,
    pause: i16,
    kind: i16,
    portfn: *mut c_void,
    queue: [u16; 16],
}
#[repr(C)]
struct Job {
    name: [u8; 80],
}
const fn title(s: &[u8]) -> [u8; 80] {
    let mut r = [0; 80];
    let mut i = 0;
    while i < s.len() && i < 79 {
        r[i] = s[i];
        i += 1;
    }
    r
}
static mut SERVER: Server = Server {
    portname: title(b"Scratch"),
    remotename: ptr::null_mut(),
    pause: 0,
    kind: 1,
    portfn: ptr::null_mut(),
    queue: [0; 16],
};
static mut JOBS: [Job; 2] = [
    Job {
        name: title(b"Example document A"),
    },
    Job {
        name: title(b"Example document B"),
    },
];
#[no_mangle]
pub static mut servers: [*mut Server; 16] = [ptr::null_mut(); 16];
#[no_mangle]
pub static mut screen: [u16; 64] = [0; 64];
#[no_mangle]
pub static mut cSpoolLines: i16 = 0;
#[no_mangle]
pub static mut iPort: i16 = 0;
#[no_mangle]
pub static mut iJob: i16 = -1;
#[no_mangle]
pub static mut wNetJobid: i16 = 0;
#[no_mangle]
pub static mut wPrio: i16 = 1;
#[no_mangle]
pub static mut iAlertMode: i16 = 100;
#[no_mangle]
pub static mut fTime: i16 = 0;
#[no_mangle]
pub static mut fSize: i16 = 0;
#[no_mangle]
pub static mut fWatchingQueues: i32 = 0;
#[no_mangle]
pub static mut dwContext: i32 = 0;
#[no_mangle]
pub static mut hInst: u16 = 1;
#[no_mangle]
pub static mut szHelpFile: [u8; 1] = [0];
static mut CLOSED: bool = false;
static mut CONFIRM: bool = true;
static mut DELETIONS: usize = 0;
static mut RESETS: usize = 0;
static mut WRITES: usize = 0;
static mut REDRAW: usize = 0;
static mut REFRESH: usize = 0;
extern "C" {
    fn JobAndPortFromLine(line: i16) -> i64;
    fn SpoolerCommand(hwnd: u16, id: u16);
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub paused: i16,
    pub kind: i16,
    pub selected: i16,
    pub jobs: Vec<String>,
    pub priority: i16,
    pub alert: i16,
    pub time: bool,
    pub size: bool,
    pub closed: bool,
    pub deletions: usize,
    pub resets: usize,
    pub writes: usize,
    pub redraw: usize,
    pub refresh: usize,
}
unsafe fn rebuild() {
    screen = [0; 64];
    screen[0] = 0x4000;
    let mut n = 1;
    for i in 0..16 {
        if SERVER.queue[i] == 0 {
            break;
        }
        screen[n] = 0x2000 | i as u16;
        n += 1;
    }
    cSpoolLines = n as i16;
}
pub fn start() {
    unsafe {
        SERVER.pause = 0;
        SERVER.kind = 1;
        SERVER.queue = [0; 16];
        SERVER.queue[0] = 1;
        SERVER.queue[1] = 2;
        servers[0] = ptr::addr_of_mut!(SERVER);
        iPort = 0;
        iJob = -1;
        wNetJobid = 0;
        wPrio = 1;
        iAlertMode = 100;
        fTime = 0;
        fSize = 0;
        CLOSED = false;
        CONFIRM = true;
        DELETIONS = 0;
        RESETS = 0;
        WRITES = 0;
        REDRAW = 0;
        REFRESH = 0;
        rebuild();
    }
}
pub fn select(line: i16) -> bool {
    unsafe {
        if line < 0 || line >= cSpoolLines {
            return false;
        }
        let result = JobAndPortFromLine(line) as i32;
        if result == -1 {
            return false;
        }
        let port = (result >> 16) as i16;
        let job = result as i16;
        if port != 0 || job < -1 || job >= 16 {
            return false;
        }
        if job >= 0 && SERVER.queue[job as usize] == 0 {
            return false;
        }
        iPort = port;
        iJob = job;
        true
    }
}
pub fn command(id: u16, confirm: bool) -> bool {
    // Allow only scratch-local branches; every real spooler/network/admin
    // operation remains explicitly unreachable.
    unsafe {
        if !matches!(id,2..=4|10..=12|25|51|52|54|100..=102) {
            return false;
        }
        CONFIRM = confirm;
        SpoolerCommand(1, id);
        true
    }
}
pub fn snapshot() -> Snapshot {
    unsafe {
        let mut jobs = Vec::new();
        for i in 0..16 {
            let n = SERVER.queue[i];
            if n == 0 {
                break;
            }
            let job = &JOBS[(n - 1) as usize];
            let len = job.name.iter().position(|b| *b == 0).unwrap_or(80);
            jobs.push(String::from_utf8_lossy(&job.name[..len]).into_owned());
        }
        Snapshot {
            paused: SERVER.pause,
            kind: SERVER.kind,
            selected: iJob,
            jobs,
            priority: wPrio,
            alert: iAlertMode,
            time: fTime != 0,
            size: fSize != 0,
            closed: CLOSED,
            deletions: DELETIONS,
            resets: RESETS,
            writes: WRITES,
            redraw: REDRAW,
            refresh: REFRESH,
        }
    }
}
#[no_mangle]
extern "C" fn DoNetDialog(_: u16) -> i32 {
    -1
}
#[no_mangle]
extern "C" fn checkconnection(_: i16) -> i32 {
    0
}
#[no_mangle]
extern "C" fn PostMessage(_: u16, msg: u16, _: u16, _: i32) -> i32 {
    unsafe {
        if msg == 0x10 {
            CLOSED = true;
        } else if msg == 0x500 {
            REFRESH += 1;
        }
    }
    1
}
#[no_mangle]
extern "C" fn WNetHoldJob(_: *mut c_char, _: u16) -> u16 {
    1
}
#[no_mangle]
extern "C" fn WNetReleaseJob(_: *mut c_char, _: u16) -> u16 {
    1
}
#[no_mangle]
extern "C" fn WNetCancelJob(_: *mut c_char, _: u16) -> u16 {
    1
}
#[no_mangle]
extern "C" fn NetError(_: u16, _: i32) {}
#[no_mangle]
extern "C" fn InvalidatePort() {
    unsafe {
        REDRAW += 1;
    }
}
#[no_mangle]
extern "C" fn GlobalLock(n: u16) -> *mut c_void {
    if !(1..=2).contains(&n) {
        return ptr::null_mut();
    }
    unsafe {
        ptr::addr_of_mut!(JOBS)
            .cast::<Job>()
            .add((n - 1) as usize)
            .cast()
    }
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: u16) -> i32 {
    1
}
#[no_mangle]
extern "C" fn lstrcpy(dst: *mut c_char, src: *mut c_char) -> *mut c_char {
    unsafe {
        for i in 0..80 {
            let b = *src.add(i);
            *dst.add(i) = b;
            if b == 0 {
                break;
            }
        }
    }
    dst
}
#[no_mangle]
extern "C" fn SpoolerError(_: i16, _: i16, _: i16, _: *mut c_char) -> i32 {
    unsafe {
        if CONFIRM {
            1
        } else {
            2
        }
    }
}
#[no_mangle]
extern "C" fn DeleteSpoolJob(server: *mut Server, job: u16) {
    unsafe {
        if server != ptr::addr_of_mut!(SERVER) {
            return;
        }
        if let Some(i) = (*server).queue.iter().position(|n| *n == job) {
            for j in i..15 {
                (*server).queue[j] = (*server).queue[j + 1];
            }
            (*server).queue[15] = 0;
            DELETIONS += 1;
            iJob = -1;
            rebuild();
        }
    }
}
#[no_mangle]
extern "C" fn ResetPort(_: *mut c_void) {
    unsafe {
        RESETS += 1;
    }
}
#[no_mangle]
extern "C" fn GetWindowText(_: u16, dst: *mut c_char, _: i32) -> i32 {
    unsafe {
        *dst = 0;
    }
    0
}
#[no_mangle]
extern "C" fn ShellAbout(_: u16, _: *mut c_char, _: *mut c_char, _: u16) -> u16 {
    0
}
#[no_mangle]
extern "C" fn LoadIcon(_: u16, _: *mut c_char) -> u16 {
    0
}
#[no_mangle]
extern "C" fn SetWinIni(_: i16, _: i16, _: *mut c_char) {
    unsafe {
        WRITES += 1;
    }
}
#[no_mangle]
extern "C" fn SetCBTrans() {}
#[no_mangle]
extern "C" fn MakeScreen() {
    unsafe {
        REDRAW += 1;
    }
}
#[no_mangle]
extern "C" fn PrinterSetup(_: u16, _: u16) -> i32 {
    0
}
#[no_mangle]
extern "C" fn SendMessage(_: u16, _: u16, _: u16, _: i32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn WinHelp(_: u16, _: *mut c_char, _: u16, _: usize) -> i32 {
    0
}
