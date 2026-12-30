//! Local host for the original tutorial Contents and Instructions procedures.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    ffi::{c_char, c_void},
};
use win31_linux::abi::Defines;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bmp {
    hbmp: u16,
}
#[derive(Clone, Debug, Default)]
pub struct State {
    pub result: Option<i32>,
    pub fonts: u16,
    pub released: u16,
    pub hints: Vec<u16>,
    pub cues: Vec<u16>,
    pub bitmap: Option<u16>,
    pub cue_removed: u16,
}
thread_local! {static HOST:RefCell<State>=RefCell::new(State::default());}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    HOST.with_borrow_mut(f)
}
#[no_mangle]
pub static mut hwndCurDlg: u16 = 0;
#[no_mangle]
pub static mut hdcClient: u16 = 1;
#[no_mangle]
pub static mut hdcDesktop: u16 = 2;
#[no_mangle]
pub static mut hfontBold: u16 = 0;
#[no_mangle]
pub static mut hfontHelv10Normal: u16 = 1;
#[no_mangle]
pub static mut hfontTmsRmn22: u16 = 0;
#[no_mangle]
pub static mut txtHelv: [c_char; 6] = [102, 105, 120, 101, 100, 0];
#[no_mangle]
pub static mut txtTmsRmn: [c_char; 6] = [102, 105, 120, 101, 100, 0];
#[no_mangle]
pub static mut fsCurDialog: u16 = 0;
#[no_mangle]
pub static mut fDrawCue: i32 = 0;
#[no_mangle]
pub static mut nCueClickStr: i32 = 0;
#[no_mangle]
pub static mut rcClickObject: Rect = Rect {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};
#[no_mangle]
pub static mut bpdEscKey: Bmp = Bmp { hbmp: 0 };
extern "C" {
    fn MenuDlgProc(hwnd: u16, msg: u16, w: u16, l: isize) -> i32;
    fn InstructionDlgProc(hwnd: u16, msg: u16, w: u16, l: isize) -> i32;
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Menu,
    Instructions,
}
pub fn state() -> State {
    with(|h| h.clone())
}
fn dispatch(mode: Mode, msg: u16, w: u16) -> i32 {
    unsafe {
        match mode {
            Mode::Menu => MenuDlgProc(1, msg, w, 0),
            Mode::Instructions => InstructionDlgProc(1, msg, w, 0),
        }
    }
}
pub fn init(mode: Mode) -> State {
    with(|h| *h = State::default());
    unsafe {
        fDrawCue = 0;
        nCueClickStr = 0;
        fsCurDialog = 0;
        hwndCurDlg = 0;
    }
    assert_eq!(dispatch(mode, 0x110, 0), 1);
    state()
}
pub fn click(mode: Mode, id: u16) -> State {
    dispatch(mode, 0x111, id);
    state()
}
pub fn blank(mode: Mode) -> State {
    dispatch(mode, 0x202, 0);
    state()
}
#[no_mangle]
pub extern "C" fn CreateLogFont(_: u16, _: *const c_char, _: i32, _: i32, _: i32) -> u16 {
    with(|s| {
        s.fonts += 1;
        10 + s.fonts
    })
}
#[no_mangle]
pub extern "C" fn SendDlgItemMessage(_: u16, _: i32, _: u16, _: u16, _: isize) -> isize {
    0
}
#[no_mangle]
pub extern "C" fn RemoveCueMsg() {
    with(|s| s.cue_removed += 1);
    unsafe {
        fDrawCue = 0;
        nCueClickStr = 0;
    }
}
#[no_mangle]
pub extern "C" fn EndDialog(_: u16, v: i32) -> i32 {
    with(|s| s.result = Some(v));
    1
}
#[no_mangle]
pub extern "C" fn SetRect(r: *mut Rect, left: i32, top: i32, right: i32, bottom: i32) -> i32 {
    if r.is_null() {
        0
    } else {
        unsafe {
            r.write(Rect {
                left,
                top,
                right,
                bottom,
            });
        }
        1
    }
}
#[no_mangle]
pub extern "C" fn DrawClickCue(_: u16, _: *mut c_void, id: u16) {
    with(|s| s.cues.push(id));
    unsafe {
        nCueClickStr = i32::from(id);
    }
}
#[no_mangle]
pub extern "C" fn GetBmpFromTopic(id: u16, out: *mut Bmp) {
    if !out.is_null() {
        with(|s| s.bitmap = Some(id));
        unsafe {
            out.write(Bmp { hbmp: 2 });
        }
    }
}
#[no_mangle]
pub extern "C" fn RemoveObject(p: *mut u16) {
    if !p.is_null() && unsafe { *p } != 0 {
        with(|s| s.released += 1);
        unsafe {
            p.write(0);
        }
    }
}
#[no_mangle]
pub extern "C" fn doHint(id: u16) {
    with(|s| s.hints.push(id));
}
pub const ROUTES: [(&str, &str); 10] = [
    ("ID_RESTART", "CHG_RESTART"),
    ("ID_START", "CHG_MENU_GROUP_INTRO"),
    ("ID_MOVE", "CHG_MENU_MAX_INTRO"),
    ("ID_MENUS", "CHG_MENU_MENU_INTRO"),
    ("ID_DIALOG_BOXES", "CHG_MENU_DLG_CONTROLS_INTRO"),
    ("ID_SWITCH", "CHG_MENU_FOCUS_INTRO"),
    ("ID_CLOSE", "CHG_MENU_CLOSING_INTRO"),
    ("ID_EXIT", "CHG_MENU_EXIT_TUTORIAL"),
    ("ID_INSTRUCTIONS", "CHG_MENU_INSTRUCTIONS"),
    ("IDD_MOUSE_LESSONS", "CHG_MENU_MOUSE_INTRO"),
];
pub fn proof(dialog: &Defines, menu: &Defines, help: &Defines) -> Result<(), String> {
    for (k, v) in ROUTES {
        let id = dialog.resolve(k).ok_or(k)?;
        let expected = menu.resolve(v).ok_or(v)?;
        let h = init(Mode::Menu);
        if h.fonts != 2 {
            return Err("original menu init".into());
        }
        let h = blank(Mode::Menu);
        if h.cues != [help.resolve("IDS_MENU_ERROR").ok_or("cue")?] {
            return Err("original cue".into());
        }
        if blank(Mode::Menu).cues.len() != 1 {
            return Err("duplicate cue".into());
        }
        let h = click(Mode::Menu, id);
        if h.result != Some(i32::from(expected)) || h.cue_removed != 1 {
            return Err(format!("route {k} {h:?}"));
        }
    }
    init(Mode::Menu);
    if click(Mode::Menu, 2).result != Some(0) {
        return Err("cancel".into());
    }
    let h = init(Mode::Instructions);
    if h.bitmap != help.resolve("IDH_BMP_ESC_KEY") || h.fonts != 2 {
        return Err("instructions init".into());
    }
    let h = click(
        Mode::Instructions,
        dialog.resolve("IDBTN1").ok_or("instruction button")?,
    );
    if h.hints != [help.resolve("IDS_INSTRUCTION_ERROR").ok_or("hint")?] {
        return Err("instruction hint".into());
    }
    let h = blank(Mode::Instructions);
    if h.hints.last() != help.resolve("IDS_INSTRUCTION_TXT_ERROR").as_ref() {
        return Err("instruction blank hint".into());
    }
    let h = click(Mode::Instructions, 2);
    if h.result != Some(1) || h.released != 3 {
        return Err(format!("instruction cleanup {h:?}"));
    }
    Ok(())
}
