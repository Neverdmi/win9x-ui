//! Scratch terminal host for unchanged original MODEMINP.C functions.
//! No serial, modem, subprocess, socket, or transfer capabilities.
#![allow(non_snake_case, non_upper_case_globals)]
use std::ptr;
pub const COLS: usize = 80;
pub const ROWS: usize = 24;
const STRIDE: usize = 82;
type Proc = unsafe extern "C" fn();
macro_rules! ints{($($name:ident=$v:expr),*)=>{$(#[no_mangle]pub static mut $name:i32=$v;)*}}
macro_rules! bytes{($($name:ident),*)=>{$(#[no_mangle]pub static mut $name:u8=0;)*}}
ints!(
    curLin = 0,
    curCol = 0,
    saveLin = 0,
    saveCol = 0,
    maxChars = 80,
    maxScreenLine = 23,
    savTopLine = 0,
    scrRgnBeg = 0,
    scrRgnEnd = 23,
    statusLine = 0,
    originMode = 0,
    protectMode = 0,
    chInsMode = 0,
    termDirty = 0,
    decPrivate = 0,
    heathPrivate = 0,
    argNdx = 0,
    argCount = 0,
    ansiArg = 0,
    p1 = 0,
    p2 = 0
);
bytes!(curAttrib, chAscii, ch);
#[no_mangle]
pub static mut argList: [i32; 11] = [0; 11];
#[no_mangle]
pub static mut attrib: [[u8; 134]; 25] = [[0; 134]; 25];
#[no_mangle]
pub static mut line25: [u8; 82] = [b' '; 82];
#[no_mangle]
pub static mut tabs: [u8; 132] = [0; 132];
#[repr(C)]
pub struct Text {
    hText: u16,
}
#[repr(C)]
pub struct Term {
    flags: u32,
}
#[repr(C)]
pub struct Params {
    emulate: i32,
}
#[no_mangle]
pub static mut hTE: Text = Text { hText: 1 };
#[no_mangle]
pub static mut termData: Term = Term { flags: 0 };
#[no_mangle]
pub static mut trmParams: Params = Params { emulate: 0 };
#[no_mangle]
pub static mut termState: Option<Proc> = None;
#[no_mangle]
pub static mut pEscTable: [Option<Proc>; 128] = [None; 128];
#[no_mangle]
pub static mut aEscTable: [Option<Proc>; 128] = [None; 128];
static mut TEXT: [[u8; STRIDE]; ROWS] = [[b' '; STRIDE]; ROWS];
static mut SEQ_LEN: usize = 0;
static mut DIGITS: usize = 0;
static mut SEMIS: usize = 0;
extern "C" {
    fn putChar(ch: i32);
    fn pCursHome();
    fn pCursRelative(dh: i32, dv: i32);
    fn pCR();
    fn pBackSpace();
    fn pTab();
    fn pSetTab();
    fn pClearTab();
    fn pSaveCursorPos();
    fn pRestoreCursorPos();
    fn pNullState();
    fn pEscSequence();
    fn pAnsiState();
    fn pClrScr();
    fn aCursor();
    fn aCursUp();
    fn aCursDn();
    fn aCursRt();
    fn aCursLt();
    fn aClearTabs();
    fn aVideo();
    fn aClrEol();
    fn aClrEop();
}
pub fn reset() {
    unsafe {
        TEXT = [[b' '; STRIDE]; ROWS];
        attrib = [[0; 134]; 25];
        line25 = [b' '; 82];
        curAttrib = 0;
        curCol = 0;
        curLin = 0;
        saveCol = 0;
        saveLin = 0;
        termState = None;
        SEQ_LEN = 0;
        DIGITS = 0;
        SEMIS = 0;
        statusLine = 0;
        protectMode = 0;
        originMode = 0;
        argNdx = 0;
        argCount = 0;
        ansiArg = 0;
        decPrivate = 0;
        heathPrivate = 0;
        for n in 0..132 {
            tabs[n] = u8::from(n % 8 == 0);
        }
        pEscTable = [Some(pNullState); 128];
        aEscTable = [Some(pNullState); 128];
        for (i, f) in [
            (b'[', pAnsiState as Proc),
            (b'7', pSaveCursorPos),
            (b'8', pRestoreCursorPos),
            (b'H', pSetTab),
        ] {
            pEscTable[i as usize] = Some(f);
        }
        for (i, f) in [
            (b'H', aCursor as Proc),
            (b'f', aCursor),
            (b'A', aCursUp),
            (b'B', aCursDn),
            (b'C', aCursRt),
            (b'D', aCursLt),
            (b'J', aClrEop),
            (b'K', aClrEol),
            (b'm', aVideo),
            (b'g', aClearTabs),
        ] {
            aEscTable[i as usize] = Some(f);
        }
    }
}
fn linefeed() {
    unsafe {
        if curLin < maxScreenLine {
            pCursRelative(0, 1);
        } else {
            for r in 0..ROWS - 1 {
                TEXT[r] = TEXT[r + 1];
                attrib[r] = attrib[r + 1];
            }
            TEXT[ROWS - 1] = [b' '; STRIDE];
            attrib[ROWS - 1] = [0; 134];
        }
    }
}
pub fn feed(data: &[u8]) {
    // Guard the historical parser's unbounded digit accumulator/trailing
    // parameter write and restrict to ASCII scratch transcript inputs.
    for &b in data.iter().take(4096) {
        unsafe {
            if b == 27 {
                termState = Some(pEscSequence);
                SEQ_LEN = 0;
                DIGITS = 0;
                SEMIS = 0;
                continue;
            }
            if let Some(handler) = termState {
                SEQ_LEN += 1;
                if b.is_ascii_digit() {
                    DIGITS += 1;
                } else {
                    DIGITS = 0;
                }
                if b == b';' {
                    SEMIS += 1;
                }
                if SEQ_LEN > 40
                    || DIGITS > 3
                    || SEMIS > 8
                    || !b.is_ascii()
                    || b == b'?'
                    || b == b'>'
                {
                    termState = None;
                    continue;
                }
                chAscii = b;
                ch = b;
                handler();
                continue;
            }
            match b {
                13 => pCR(),
                10 => linefeed(),
                8 => pBackSpace(),
                9 => pTab(),
                12 => pClrScr(),
                32..=126 => {
                    putChar(i32::from(b));
                    if curCol < maxChars - 1 {
                        pCursRelative(1, 0);
                    } else {
                        pCR();
                        linefeed();
                    }
                }
                _ => {}
            }
        }
    }
}
pub fn clear() {
    unsafe {
        pClrScr();
        statusLine = 0;
    }
}
pub fn cursor() -> (usize, usize) {
    unsafe { (curLin as usize, curCol as usize) }
}
pub fn row(r: usize) -> Vec<u8> {
    if r >= ROWS {
        return vec![];
    }
    unsafe { TEXT[r][..COLS].to_vec() }
}
pub fn attribute(r: usize, c: usize) -> u8 {
    if r >= ROWS || c >= COLS {
        return 0;
    }
    unsafe { attrib[r][c] & 0x3f }
}
#[no_mangle]
extern "C" fn GlobalLock(_: u16) -> *mut u8 {
    ptr::addr_of_mut!(TEXT).cast()
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: u16) {}
#[no_mangle]
extern "C" fn blockMove(src: *mut u8, dst: *mut u8, n: i32) {
    if n > 0 && n <= 4096 {
        unsafe {
            ptr::copy(src, dst, n as usize);
        }
    }
}
#[no_mangle]
extern "C" fn termCleanUp() {}
#[no_mangle]
extern "C" fn clrChars(r: i32, start: i32, end: i32) {
    unsafe {
        if r < 0 || r >= ROWS as i32 {
            return;
        }
        for c in start.max(0)..=end.min(COLS as i32 - 1) {
            TEXT[r as usize][c as usize] = b' ';
            attrib[r as usize][c as usize] = 0;
        }
    }
}
#[no_mangle]
extern "C" fn clrLines(first: i32, last: i32) {
    for r in first.max(0)..=last.min(ROWS as i32 - 1) {
        clrChars(r, 0, COLS as i32 - 1);
    }
}
#[no_mangle]
extern "C" fn getUnprot(r: i32, c: i32, out_r: *mut i32, out_c: *mut i32) {
    unsafe {
        *out_r = r;
        *out_c = c;
    }
}
