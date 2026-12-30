//! Native host callbacks for the original File Manager display-options dialog.
use super::{keysyms, Dta, Ui, R};
use std::cell::RefCell;
use std::path::Path;
use win31_linux::abi::Defines;
use win31_linux::dialog::{read_dialog, Dialog};
use win31_linux::model::{label, Rect};
use x11rb::connection::Connection;

use x11rb::protocol::Event;

const WM_INITDIALOG: u16 = 0x0110;
const WM_COMMAND: u16 = 0x0111;
const WM_MDIGETACTIVE: u16 = 0x0229;
const MDI: u16 = 1;
const ACTIVE: u16 = 2;
const DIRECTORY: u16 = 3;
const SEARCH: u16 = 4;
const DIALOG: u16 = 5;
const HELP_MESSAGE: u16 = 0xc123;
const IDOK: u16 = 1;
const IDCANCEL: u16 = 2;

#[derive(Clone, Copy)]
pub struct ViewIds {
    controls: [u16; 4],
    bits: [u16; 4],
    plus: u16,
    help: u16,
    gww: u16,
    cd: u16,
    fs: u16,
    pub readonly: u16,
    pub hidden: u16,
    pub dir: u16,
}
impl ViewIds {
    pub fn load(source: &Path) -> R<Self> {
        let a = Defines::read(source.join("WINFILE.H"))?;
        let b = Defines::read(source.join("WFDLGS.H"))?;
        let val = |d: &Defines, key: &str| -> R<u16> {
            d.resolve(key)
                .ok_or_else(|| format!("missing {key}").into())
        };
        let header = std::fs::read_to_string(source.join("WINFILE.H"))?;
        let expression = header
            .lines()
            .find_map(|line| {
                let mut it = line.split_whitespace();
                if it.next() == Some("#define") && it.next() == Some("FS_CHANGEDISPLAY") {
                    Some(it.collect::<String>())
                } else {
                    None
                }
            })
            .ok_or("missing FS_CHANGEDISPLAY")?;
        let delta = expression
            .strip_prefix("(WM_USER+")
            .and_then(|x| x.strip_suffix(')'))
            .ok_or("unsupported FS_CHANGEDISPLAY")?;
        let n = if let Some(h) = delta.strip_prefix("0x") {
            u16::from_str_radix(h, 16)?
        } else {
            delta.parse::<u16>()?
        };
        let out = Self {
            controls: [
                val(&b, "IDD_SIZE")?,
                val(&b, "IDD_DATE")?,
                val(&b, "IDD_TIME")?,
                val(&b, "IDD_FLAGS")?,
            ],
            bits: [
                val(&a, "VIEW_SIZE")?,
                val(&a, "VIEW_DATE")?,
                val(&a, "VIEW_TIME")?,
                val(&a, "VIEW_FLAGS")?,
            ],
            plus: val(&a, "VIEW_PLUSES")?,
            help: val(&b, "IDD_HELP")?,
            gww: val(&a, "GWW_VIEW")?,
            cd: val(&a, "CD_VIEW")?,
            fs: 0x400u16.checked_add(n).ok_or("message overflow")?,
            readonly: val(&a, "ATTR_READONLY")?,
            hidden: val(&a, "ATTR_HIDDEN")?,
            dir: val(&a, "ATTR_DIR")?,
        };
        let mut used = 0;
        for bit in out.bits.into_iter().chain([out.plus]) {
            if bit.count_ones() != 1 || used & bit != 0 {
                return Err("invalid detail mask".into());
            }
            used |= bit;
        }
        Ok(out)
    }
    pub fn all(self) -> u16 {
        self.bits.iter().fold(0, |v, b| v | b)
    }
    pub fn names_only(self, view: u16) -> u16 {
        view & self.plus
    }
    pub fn all_details(self, view: u16) -> u16 {
        (view & self.plus) | self.all()
    }
    fn options(self, view: u16) -> [bool; 4] {
        self.bits.map(|b| view & b != 0)
    }
    pub fn format_header(self, view: u16, chars: usize) -> String {
        self.format_cells(
            view,
            "Name".to_string(),
            ["Bytes".into(), "Date".into(), "Time".into(), "Attr".into()],
            chars,
        )
    }
    pub fn format_row(self, view: u16, name: &str, d: &Dta, chars: usize) -> String {
        let dir = d.attrib & self.dir != 0;
        let name = format!("{} {}", if dir { ">" } else { " " }, name);
        let date = format!(
            "{:04}-{:02}-{:02}",
            1980 + (d.date >> 9),
            (d.date >> 5) & 15,
            d.date & 31
        );
        let time = format!("{:02}:{:02}", d.time >> 11, (d.time >> 5) & 63);
        let flags = format!(
            "{}{}{}",
            if d.attrib & self.readonly != 0 {
                "R"
            } else {
                "-"
            },
            if d.attrib & self.hidden != 0 {
                "H"
            } else {
                "-"
            },
            if dir { "D" } else { "-" }
        );
        self.format_cells(
            view,
            name,
            [
                if dir {
                    String::new()
                } else {
                    d.length.to_string()
                },
                date,
                time,
                flags,
            ],
            chars,
        )
    }
    fn format_cells(self, view: u16, name: String, values: [String; 4], chars: usize) -> String {
        let enabled = self.options(view);
        let widths = [10usize, 10, 5, 4];
        let used = (0..4)
            .filter(|&i| enabled[i])
            .map(|i| widths[i] + 2)
            .sum::<usize>();
        let name_width = chars.saturating_sub(used).max(8).min(40);
        let shown = name.chars().take(name_width).collect::<String>();
        let mut line = format!("{shown:<name_width$}");
        for i in 0..4 {
            if enabled[i] {
                let w = widths[i];
                line.push_str(&format!("  {:>w$}", values[i]));
            }
        }
        line
    }
}
#[derive(Clone, Copy)]
struct Host {
    ids: ViewIds,
    view: u16,
    checked: [bool; 4],
    search: bool,
    done: Option<bool>,
    refresh: u32,
    help: u32,
    invalid: bool,
}
std::thread_local! {
    static HOST: RefCell<Option<Host>>=const{RefCell::new(None)};
}
extern "C" {
    fn OtherDlgProc(hdlg: u16, msg: u16, wparam: u16, lparam: i32) -> i32;
}
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static hwndMDIClient: u16 = MDI;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static hwndSearch: u16 = SEARCH;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static wHelpMessage: u16 = HELP_MESSAGE;

fn host<T>(default: T, f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|cell| match cell.borrow_mut().as_mut() {
        Some(h) => f(h),
        None => default,
    })
}
#[no_mangle]
extern "C" fn SendMessage(hwnd: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |h| {
        if hwnd == MDI && msg == WM_MDIGETACTIVE && wp == 0 && lp == 0 {
            return i32::from(if h.search { SEARCH } else { ACTIVE });
        }
        if msg == h.ids.fs && wp == h.ids.cd && h.done == Some(true) {
            if !h.search && hwnd == DIRECTORY && (0..=65535).contains(&lp) {
                h.view = lp as u16;
                h.refresh += 1;
                return 1;
            }
            if h.search && hwnd == SEARCH && lp == 0 {
                h.refresh += 1;
                return 1;
            }
        }
        h.invalid = true;
        0
    })
}
#[no_mangle]
extern "C" fn GetWindowWord(hwnd: u16, index: u16) -> u16 {
    host(0, |h| {
        if hwnd == (if h.search { SEARCH } else { ACTIVE }) && index == h.ids.gww {
            h.view
        } else {
            h.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn SetWindowWord(hwnd: u16, index: u16, val: u16) -> u16 {
    host(0, |h| {
        if h.search && hwnd == SEARCH && index == h.ids.gww && h.done == Some(true) {
            let old = h.view;
            h.view = val;
            old
        } else {
            h.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn CheckDlgButton(hwnd: u16, id: u16, val: u16) -> i32 {
    host(0, |h| {
        if hwnd == DIALOG {
            if let Some(i) = h.ids.controls.iter().position(|&v| v == id) {
                h.checked[i] = val != 0;
                return 1;
            }
        }
        h.invalid = true;
        0
    })
}
#[no_mangle]
extern "C" fn IsDlgButtonChecked(hwnd: u16, id: u16) -> u16 {
    host(0, |h| {
        if hwnd == DIALOG {
            if let Some(i) = h.ids.controls.iter().position(|&v| v == id) {
                return u16::from(h.checked[i]);
            }
        }
        h.invalid = true;
        0
    })
}
#[no_mangle]
extern "C" fn EndDialog(hwnd: u16, result: i32) -> i32 {
    host(0, |h| {
        if hwnd == DIALOG && h.done.is_none() {
            h.done = Some(result != 0);
            1
        } else {
            h.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn HasDirWindow(hwnd: u16) -> u16 {
    host(0, |h| {
        if !h.search && hwnd == ACTIVE {
            DIRECTORY
        } else if h.search && hwnd == SEARCH {
            0
        } else {
            h.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn WFHelp(hwnd: u16) {
    host((), |h| {
        if hwnd == DIALOG {
            h.help += 1;
        } else {
            h.invalid = true;
        }
    });
}
impl Host {
    fn init(ids: ViewIds, view: u16, search: bool) -> R<Self> {
        let mut h = Self {
            ids,
            view,
            checked: [false; 4],
            search,
            done: None,
            refresh: 0,
            help: 0,
            invalid: false,
        };
        h.call(WM_INITDIALOG, 0)?;
        Ok(h)
    }
    fn call(&mut self, msg: u16, wp: u16) -> R<()> {
        if self.done.is_some() {
            return Err("dialog already closed".into());
        }
        HOST.with(|c| {
            if c.borrow().is_some() {
                return Err("dialog host reentrant call".into());
            }
            *c.borrow_mut() = Some(*self);
            unsafe {
                OtherDlgProc(DIALOG, msg, wp, 0);
            }
            *self = c.borrow_mut().take().ok_or("missing dialog state")?;
            if self.invalid {
                return Err("unexpected original handler callback".into());
            }
            Ok(())
        })
    }
    fn click(&mut self, id: u16) -> R<()> {
        // BS_AUTOCHECKBOX is mutated by USER before WM_COMMAND.
        if let Some(i) = self.ids.controls.iter().position(|&v| v == id) {
            self.checked[i] = !self.checked[i];
        }
        self.call(WM_COMMAND, id)
    }
}
pub fn proof(ids: ViewIds) -> R<()> {
    for search in [false, true] {
        for mask in 0..16 {
            let initial = ids.plus
                | (0..4)
                    .filter(|i| mask & (1 << i) != 0)
                    .fold(0, |v, i| v | ids.bits[i]);
            let mut h = Host::init(ids, initial, search)?;
            if h.checked != ids.options(initial) {
                return Err("original init state mismatch".into());
            }
            for id in ids.controls {
                h.click(id)?;
            }
            h.click(IDOK)?;
            if h.done != Some(true)
                || h.refresh != 1
                || h.view != (ids.plus | (ids.all() & !initial))
            {
                return Err("original apply mismatch".into());
            }
        }
    }
    let mut h = Host::init(ids, ids.all(), false)?;
    h.click(ids.help)?;
    h.click(ids.controls[0])?;
    h.click(IDCANCEL)?;
    if h.done != Some(false) || h.refresh != 0 || h.view != ids.all() || h.help != 1 {
        return Err("original cancel/help mismatch".into());
    }
    // Actual column layout also follows the flags, not a cosmetic checkbox.
    let header = ids.format_header(ids.bits[0], 80);
    if !header.contains("Bytes")
        || header.contains("Date")
        || header.contains("Time")
        || header.contains("Attr")
    {
        return Err("column model mismatch".into());
    }
    println!(
        "WINFILE_OTHERDLG_PROOF_OK: 32 original apply cases, cancel/help and column projection"
    );
    Ok(())
}
fn bounds(d: &win31_linux::dialog::DluRect) -> Rect {
    Rect {
        x: d.x * 2,
        y: d.y * 2,
        w: d.w * 2,
        h: d.h * 2,
    }
}
fn frame(ui: &Ui, r: Rect) -> R<()> {
    if r.w == 0 || r.h == 0 {
        return Ok(());
    }
    for line in [
        Rect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: 1,
        },
        Rect {
            x: r.x,
            y: r.y + r.h as i16 - 1,
            w: r.w,
            h: 1,
        },
        Rect {
            x: r.x,
            y: r.y,
            w: 1,
            h: r.h,
        },
        Rect {
            x: r.x + r.w as i16 - 1,
            y: r.y,
            w: 1,
            h: r.h,
        },
    ] {
        ui.fill(line, ui.ink)?;
    }
    Ok(())
}
fn draw(ui: &Ui, d: &Dialog, defs: &Defines, h: &Host) -> R<()> {
    ui.fill(
        Rect {
            x: 0,
            y: 0,
            w: ui.width,
            h: ui.height,
        },
        ui.bg,
    )?;
    for c in &d.controls {
        let r = bounds(&c.rect);
        let text = label(&c.label);
        if c.style.contains("BS_GROUPBOX") {
            let border = Rect {
                x: r.x,
                y: r.y + 7,
                w: r.w,
                h: r.h.saturating_sub(7),
            };
            frame(ui, border)?;
            ui.fill(
                Rect {
                    x: r.x + 5,
                    y: r.y,
                    w: (text.chars().count() * 6 + 4) as u16,
                    h: 12,
                },
                ui.bg,
            )?;
            ui.text(r.x + 7, r.y + 10, &text, ui.ink)?;
        } else if c.style.contains("BS_AUTOCHECKBOX") {
            let id = defs.resolve(&c.id).ok_or("unknown checkbox control")?;
            let idx = h
                .ids
                .controls
                .iter()
                .position(|&v| v == id)
                .ok_or("unexpected checkbox")?;
            let check = Rect {
                x: r.x,
                y: r.y + 2,
                w: 12,
                h: 12,
            };
            ui.fill(check, ui.white)?;
            frame(ui, check)?;
            if h.checked[idx] {
                ui.text(r.x + 3, r.y + 12, "X", ui.ink)?;
            }
            ui.text(r.x + 18, r.y + 13, &text, ui.ink)?;
        } else if c.style.contains("PUSHBUTTON") {
            frame(ui, r)?;
            let x = r.x + ((r.w as i16 - (text.chars().count() * 6) as i16) / 2).max(2);
            ui.text(x, r.y + (r.h as i16 + 10) / 2, &text, ui.ink)?;
        } else {
            return Err("unsupported OTHERDLG control class".into());
        }
    }
    ui.c.flush()?;
    Ok(())
}
pub fn show(source: &Path, parent: u32, ids: ViewIds, view: u16) -> R<u16> {
    let d = read_dialog(source.join("messages/usa/WINFILE.DLG"), "OTHERDLG")?;
    let defs = Defines::read(source.join("WFDLGS.H"))?;
    if d.rect.w > 400
        || d.rect.h > 400
        || d.controls.len() != 8
        || d.controls.iter().any(|c| {
            c.rect.x < 0
                || c.rect.y < 0
                || c.rect.x as u16 + c.rect.w > d.rect.w
                || c.rect.y as u16 + c.rect.h > d.rect.h
        })
    {
        return Err("unexpected original dialog geometry".into());
    }
    let ui = Ui::new_for(&d.caption, Some((d.rect.w * 2, d.rect.h * 2)), Some(parent))?;
    let mut h = Host::init(ids, view, false)?;
    draw(&ui, &d, &defs, &h)?;
    println!("WINFILE_OTHERDLG_OPEN {view}");
    while h.done.is_none() {
        match ui.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => draw(&ui, &d, &defs, &h)?,
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(c) = d.controls.iter().rev().find(|c| {
                    !c.style.contains("BS_GROUPBOX")
                        && bounds(&c.rect).contains(e.event_x, e.event_y)
                }) {
                    let id = defs.resolve(&c.id).ok_or("unknown dialog control ID")?;
                    h.click(id)?;
                    if id == ids.help {
                        println!("WINFILE_OTHERDLG_HELP {}", h.help);
                    }
                    draw(&ui, &d, &defs, &h)?;
                }
            }
            Event::KeyPress(e) => {
                let keys = keysyms(&ui, e.detail)?;
                if keys.contains(&0xff1b) {
                    h.click(IDCANCEL)?;
                } else if keys.contains(&0xff0d) {
                    h.click(IDOK)?;
                }
            }
            Event::ClientMessage(e)
                if e.type_ == ui.wm_protocols && e.data.as_data32()[0] == ui.wm_delete =>
            {
                h.click(IDCANCEL)?
            }
            Event::DestroyNotify(e) if e.window == ui.w => {
                h.click(IDCANCEL)?;
                break;
            }
            _ => {}
        }
    }
    // Dropping this separate X11 connection destroys its own dialog window.
    // Apply only if the unchanged C handler issued the change-display callback.
    match h.done {
        Some(true) if h.refresh == 1 => {
            println!("WINFILE_OTHERDLG_APPLY {} {}", view, h.view);
            Ok(h.view)
        }
        Some(false) if h.refresh == 0 => {
            println!("WINFILE_OTHERDLG_CANCEL {view}");
            Ok(view)
        }
        _ => Err("original dialog completed without valid message".into()),
    }
}
