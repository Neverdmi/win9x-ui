use x11rb::protocol::xproto::ConnectionExt;
// Local, inert Packager metadata editor. No command execution or OLE activation.
#[path = "packager_ui.rs"]
mod ui;
use std::{
    cell::RefCell,
    ffi::{c_char, CStr},
    path::Path,
};
use ui::{bounds, control_id, draw_dialog, validate_dialog, Edit, Window, R};
use win31_linux::{
    abi::Defines,
    dialog::read_dialog,
    model::{Action, Rect, State},
    resource::read_menu,
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::KeyButMask, Event},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Label,
    Command,
}
#[derive(Clone, Copy)]
struct Ids {
    label: u16,
    icon: u16,
    command: u16,
}
impl Ids {
    fn read(src: &Path) -> R<Self> {
        let d = Defines::read(src.join("OLERC.H"))?;
        let get = |n: &str| -> R<u16> { d.resolve(n).ok_or_else(|| format!("missing {n}").into()) };
        Ok(Self {
            label: get("IDD_LABEL")?,
            icon: get("IDD_ICONTEXT")?,
            command: get("IDD_COMMAND")?,
        })
    }
    fn field(self, k: Kind) -> u16 {
        if k == Kind::Label {
            self.icon
        } else {
            self.command
        }
    }
}
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static mut szIconText: [u8; 64] = [0; 64];
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static mut szCommand: [u8; 500] = [0; 500];
extern "C" {
    fn fnChangeText(h: u16, msg: u32, wp: u16, lp: i32) -> i32;
    fn fnChangeCmdText(h: u16, msg: u32, wp: u16, lp: i32) -> i32;
    fn CmlWriteToNative(c: *const Cml, out: *mut *mut u8) -> u32;
}
#[repr(C)]
struct Cml {
    link: i16,
    text: [u8; 500],
}
const _: () = assert!(std::mem::offset_of!(Cml, text) == 2);
#[derive(Clone)]
struct Host {
    kind: Kind,
    ids: Ids,
    edit: Edit,
    done: Option<i32>,
    invalid: bool,
}
std::thread_local! {
    static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};
    static OUTPUT:RefCell<Option<(usize,usize)>>=const{RefCell::new(None)};
}
fn host<T>(default: T, f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|h| match h.borrow_mut().as_mut() {
        Some(x) => f(x),
        None => default,
    })
}
unsafe fn buf(k: Kind) -> (*mut u8, usize) {
    match k {
        Kind::Label => (std::ptr::addr_of_mut!(szIconText).cast(), 64),
        Kind::Command => (std::ptr::addr_of_mut!(szCommand).cast(), 500),
    }
}
unsafe fn set_global(k: Kind, text: &str) {
    let (p, cap) = buf(k);
    std::ptr::write_bytes(p, 0, cap);
    std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len().min(cap - 1));
}
unsafe fn get_global(k: Kind) -> String {
    CStr::from_ptr(buf(k).0.cast())
        .to_string_lossy()
        .into_owned()
}
#[no_mangle]
extern "C" fn GetDlgItem(h: u16, id: u16) -> u16 {
    host(0, |s| {
        if h == 1 && id == s.ids.field(s.kind) {
            id
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn SetDlgItemText(h: u16, id: u16, p: *const c_char) -> i32 {
    host(0, |s| {
        if h == 1 && id == s.ids.field(s.kind) && p.cast::<u8>() == buf(s.kind).0 {
            s.edit.text = CStr::from_ptr(p).to_string_lossy().into_owned();
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn SendDlgItemMessage(h: u16, id: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |s| {
        if h == 1 && id == s.ids.field(s.kind) && msg == 0xc5 && wp <= 499 && lp == 0 {
            s.edit.limit = wp as usize;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn PostMessage(h: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |s| {
        if h == 1 && msg == 0x28 && wp == s.ids.field(s.kind) && lp == 1 {
            s.edit.selected_all = true;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn GetDlgItemText(h: u16, id: u16, p: *mut c_char, max: i32) -> i32 {
    host(0, |s| {
        let (dst, cap) = buf(s.kind);
        if h != 1 || id != s.ids.field(s.kind) || dst != p.cast() || max <= 0 {
            s.invalid = true;
            return 0;
        }
        let n = s.edit.text.len().min(cap - 1).min(max as usize - 1);
        std::ptr::write_bytes(dst, 0, cap);
        std::ptr::copy_nonoverlapping(s.edit.text.as_ptr(), dst, n);
        n as i32
    })
}
#[no_mangle]
extern "C" fn EndDialog(h: u16, value: i32) -> i32 {
    host(0, |s| {
        if h == 1 && s.done.is_none() {
            s.done = Some(value);
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn lstrlen(p: *const c_char) -> i32 {
    CStr::from_ptr(p).to_bytes().len().min(i32::MAX as usize) as i32
}
#[no_mangle]
unsafe extern "C" fn MemWrite(cursor: *mut *mut u8, p: *const u8, n: u32) -> u32 {
    if cursor.is_null() || p.is_null() {
        return 0;
    }
    let at = *cursor as usize;
    let end = match at.checked_add(n as usize) {
        Some(v) => v,
        None => return 0,
    };
    if !OUTPUT.with(|b| b.borrow().is_some_and(|(lo, hi)| at >= lo && end <= hi)) {
        return 0;
    }
    std::ptr::copy_nonoverlapping(p, *cursor, n as usize);
    *cursor = (*cursor).add(n as usize);
    n
}
impl Host {
    fn init(k: Kind, ids: Ids, text: &str) -> R<Self> {
        if !text.is_ascii() || text.as_bytes().contains(&0) || text.len() >= unsafe { buf(k).1 } {
            return Err("scratch metadata outside original bounds".into());
        }
        unsafe {
            set_global(k, text);
        }
        let mut s = Self {
            kind: k,
            ids,
            edit: Edit {
                text: String::new(),
                limit: 0,
                selected_all: false,
                checked: false,
                enabled: true,
            },
            done: None,
            invalid: false,
        };
        s.call(0x110, 0)?;
        Ok(s)
    }
    fn call(&mut self, msg: u32, wp: u16) -> R<()> {
        HOST.with(|v| {
            if v.borrow().is_some() {
                return Err("Packager host reentrancy".into());
            }
            *v.borrow_mut() = Some(self.clone());
            unsafe {
                if self.kind == Kind::Label {
                    fnChangeText(1, msg, wp, 0);
                } else {
                    fnChangeCmdText(1, msg, wp, 0);
                }
            }
            *self = v.borrow_mut().take().ok_or("host state disappeared")?;
            if self.invalid {
                return Err("unexpected original Packager callback".into());
            }
            Ok(())
        })
    }
    fn accepted(&self) -> bool {
        self.done == Some(if self.kind == Kind::Label { 0 } else { 1 })
    }
    fn value(&self) -> String {
        unsafe { get_global(self.kind) }
    }
}
fn native_command(text: &str) -> R<Vec<u8>> {
    if !text.is_ascii() || text.as_bytes().contains(&0) || text.len() > 499 {
        return Err("invalid inert command text".into());
    }
    let mut data = Cml {
        link: 0,
        text: [0; 500],
    };
    data.text[..text.len()].copy_from_slice(text.as_bytes());
    let expected = text.len() + 3;
    let bytes = unsafe { CmlWriteToNative(&data, std::ptr::null_mut()) } as usize;
    if bytes != expected {
        return Err("native serializer length mismatch".into());
    }
    let mut out = vec![0u8; bytes];
    let mut cursor = out.as_mut_ptr();
    OUTPUT.with(|b| *b.borrow_mut() = Some((cursor as usize, cursor as usize + bytes)));
    let result = unsafe { CmlWriteToNative(&data, &mut cursor) };
    OUTPUT.with(|b| *b.borrow_mut() = None);
    if result as usize != bytes
        || cursor as usize != out.as_ptr() as usize + bytes
        || out[..2] != [0, 0]
        || out[2..bytes - 1] != *text.as_bytes()
        || out[bytes - 1] != 0
    {
        return Err("native serializer output mismatch".into());
    }
    Ok(out)
}
fn proof(ids: Ids) -> R<()> {
    let mut label = Host::init(Kind::Label, ids, "before")?;
    if label.edit.limit != 39 || !label.edit.selected_all {
        return Err("label initial state mismatch".into());
    }
    label.edit.key(b'X' as u32, false);
    label.call(0x111, 1)?;
    if !label.accepted() || label.value() != "X" {
        return Err("original label apply mismatch".into());
    }
    let mut cancel = Host::init(Kind::Label, ids, "keep")?;
    cancel.edit.text = "discard".into();
    cancel.call(0x111, 2)?;
    if cancel.accepted() || cancel.value() != "keep" {
        return Err("original label cancel mismatch".into());
    }
    let mut command = Host::init(Kind::Command, ids, "inert")?;
    if command.edit.limit != 499 {
        return Err("command limit mismatch".into());
    }
    command.edit.text = "q".repeat(100);
    command.call(0x111, 1)?;
    if !command.accepted() || command.value().len() != 79 {
        return Err("original command bounded-copy mismatch".into());
    }
    native_command(&command.value())?;
    let mut cancel = Host::init(Kind::Command, ids, "keep")?;
    cancel.edit.text = "discard".into();
    cancel.call(0x111, 2)?;
    if cancel.accepted() || cancel.value() != "keep" {
        return Err("original command cancel mismatch".into());
    }
    println!("PACKAGER_ORIGINAL_PROOF_OK label/cmd init apply cancel, original 79 byte copy and serializer");
    Ok(())
}
fn dialog(src: &Path, parent: u32, ids: Ids, k: Kind, previous: &str) -> R<Option<String>> {
    let rc = src.join("messages/usa/PACKAGER.RC");
    let defs = Defines::read(src.join("OLERC.H"))?;
    let d = read_dialog(
        rc,
        if k == Kind::Label {
            "DTCHANGETEXT"
        } else {
            "DTCHANGECMDTEXT"
        },
    )?;
    validate_dialog(&d)?;
    let w = Window::new(&d.caption, (d.rect.w * 2, d.rect.h * 2), Some(parent))?;
    let mut h = Host::init(k, ids, previous)?;
    draw_dialog(&w, &d, &defs, &h.edit, |_| true)?;
    println!("PACKAGER_DIALOG_OPEN {k:?}");
    while h.done.is_none() {
        match w.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => {}
            Event::KeyPress(e) => {
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let key = w.keysym(e.detail, e.state.contains(KeyButMask::SHIFT))?;
                if key == 0xff0d {
                    h.call(0x111, 1)?;
                } else if key == 0xff1b {
                    h.call(0x111, 2)?;
                } else {
                    h.edit.key(key, ctrl);
                }
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(c) = d
                    .controls
                    .iter()
                    .find(|c| bounds(&c.rect).contains(e.event_x, e.event_y))
                {
                    if c.class.eq_ignore_ascii_case("edit") {
                        h.edit.selected_all = false;
                    } else {
                        let id = control_id(c, &defs)?;
                        h.call(0x111, id)?;
                    }
                }
            }
            Event::ClientMessage(e) if w.is_close(&e) => h.call(0x111, 2)?,
            Event::DestroyNotify(e) if e.window == w.xid => {
                h.call(0x111, 2)?;
                break;
            }
            _ => {}
        }
        if h.done.is_none() {
            draw_dialog(&w, &d, &defs, &h.edit, |_| true)?;
        }
    }
    let value = h.accepted().then(|| h.value());
    println!(
        "PACKAGER_DIALOG_{:?}_{}",
        k,
        if value.is_some() { "APPLY" } else { "CANCEL" }
    );
    Ok(value)
}
fn gui(src: &Path, ids: Ids, smoke: bool) -> R<()> {
    let mut menu = State::new(read_menu(
        src.join("messages/usa/PACKAGER.RC"),
        "ID_APPLICATION",
    )?);
    let mut label = String::from("Scratch package");
    let mut command = String::from("inert preview");
    let w = Window::new("Object Packager - inert local metadata", (640, 360), None)?;
    loop {
        w.clear()?;
        let width = w.w;
        let half = width / 2;
        for (x, title, text) in [
            (4, "Appearance", label.as_str()),
            (half as i16 + 4, "Content", command.as_str()),
        ] {
            w.fill(
                Rect {
                    x,
                    y: 30,
                    w: half.saturating_sub(8),
                    h: w.h.saturating_sub(50),
                },
                w.white,
            )?;
            w.frame(
                Rect {
                    x,
                    y: 30,
                    w: half.saturating_sub(8),
                    h: w.h.saturating_sub(50),
                },
                w.ink,
            )?;
            w.text(x + 8, 48, title, w.ink, 40)?;
            w.text(x + 8, 74, text, w.ink, half.saturating_sub(24) as usize / 6)?;
        }
        let bytes = native_command(&command)?;
        w.text(
            8,
            w.h.saturating_sub(6) as i16,
            &format!(
                "Inert command data: {} bytes. No execution or external objects.",
                bytes.len()
            ),
            w.ink,
            95,
        )?;
        w.menu(&menu)?;
        if smoke {
            w.conn.get_geometry(w.xid)?.reply()?;
            println!("PACKAGER_X11_SMOKE_OK");
            break;
        }
        match w.conn.wait_for_event()? {
            Event::ButtonPress(e) if e.detail == 1 => match menu.click(e.event_x, e.event_y) {
                Action::Command(c) => match c.as_str() {
                    "IDM_LABEL" => {
                        if let Some(v) = dialog(src, w.xid, ids, Kind::Label, &label)? {
                            label = v;
                            println!("PACKAGER_LABEL {label}");
                        }
                    }
                    "IDM_COMMAND" => {
                        if let Some(v) = dialog(src, w.xid, ids, Kind::Command, &command)? {
                            command = v;
                            println!(
                                "PACKAGER_COMMAND_INERT {} bytes",
                                native_command(&command)?.len()
                            );
                        }
                    }
                    "IDM_NEW" => {
                        label.clear();
                        command.clear();
                    }
                    "IDM_EXIT" => break,
                    _ => println!("PACKAGER_UNPORTED_COMMAND {c}"),
                },
                _ => {}
            },
            Event::ClientMessage(e) if w.is_close(&e) => break,
            Event::KeyPress(e) if w.keysym(e.detail, false)? == 0xff1b => {
                if menu.is_open() {
                    menu.close();
                } else {
                    break;
                }
            }
            Event::DestroyNotify(e) if e.window == w.xid => break,
            _ => {}
        }
    }
    Ok(())
}
pub fn run() -> R<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args.len() > 2 {
        return Err("usage: packager-native SOURCE [--proof|--smoke]".into());
    }
    let src = Path::new(&args[0]);
    let ids = Ids::read(src)?;
    proof(ids)?;
    match args.get(1).map(String::as_str) {
        Some("--proof") => Ok(()),
        Some("--smoke") => gui(src, ids, true),
        None => gui(src, ids, false),
        _ => Err("invalid argument".into()),
    }
}
