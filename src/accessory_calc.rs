//! A bounded native Rust host for original Calculator command and arithmetic routines.
#![allow(non_snake_case, non_upper_case_globals)]
use std::error::Error;
use std::{
    collections::BTreeMap,
    ffi::{c_char, CStr, CString},
    path::Path,
    sync::Mutex,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[no_mangle]
pub static mut hgWnd: i32 = 1;
#[no_mangle]
pub static mut hStatBox: i32 = 0;
#[no_mangle]
pub static mut fpNum: f64 = 0.;
#[no_mangle]
pub static mut fpLastNum: f64 = 0.;
#[no_mangle]
pub static mut fpParNum: [f64; 25] = [0.; 25];
#[no_mangle]
pub static mut fpPrecNum: [f64; 25] = [0.; 25];
#[no_mangle]
pub static mut fpMem: f64 = 0.;
#[no_mangle]
pub static mut fpTrigType: [f64; 3] = [57.2957795130823, 1.0, 63.6619772367581];
#[no_mangle]
pub static mut nCalc: i16 = 1;
#[no_mangle]
pub static mut nRadix: i16 = 10;
#[no_mangle]
pub static mut nDecNum: i16 = 1;
#[no_mangle]
pub static mut nTempCom: i16 = 0;
#[no_mangle]
pub static mut nParNum: i16 = 0;
#[no_mangle]
pub static mut nPrecNum: i16 = 0;
#[no_mangle]
pub static mut nOpCode: i16 = 0;
#[no_mangle]
pub static mut nTrig: i16 = 0;
#[no_mangle]
pub static mut nOp: [i16; 25] = [0; 25];
#[no_mangle]
pub static mut nPrecOp: [i16; 25] = [0; 25];
#[no_mangle]
pub static mut nLastChar: i16 = 0;
#[no_mangle]
pub static mut nDecMode: i16 = 0;
#[no_mangle]
pub static mut nHexMode: i16 = 0;
#[no_mangle]
pub static mut nNumZeros: i16 = 0;
#[no_mangle]
pub static mut bHyp: i32 = 0;
#[no_mangle]
pub static mut bInv: i32 = 0;
#[no_mangle]
pub static mut bError: i32 = 0;
#[no_mangle]
pub static mut bDecp: i32 = 0;
#[no_mangle]
pub static mut bFE: i32 = 0;
#[no_mangle]
pub static mut szBlank: [c_char; 6] = [0; 6];
#[no_mangle]
pub static mut szfpNum: [c_char; 50] = [0; 50];
#[no_mangle]
pub static mut szDec: [c_char; 5] = [46, 0, 0, 0, 0];
#[no_mangle]
pub static mut dwChop: u32 = u32::MAX;
#[no_mangle]
pub static mut rgpsz: [*const c_char; 78] = [std::ptr::null(); 78];
#[no_mangle]
pub static mut xLen: i16 = 260;
#[no_mangle]
pub static mut xBordAdd: i16 = 0;
#[no_mangle]
pub static mut tmy: i16 = 16;
#[no_mangle]
pub static mut tmw: i16 = 0;
#[no_mangle]
pub static mut yTr: [i16; 2] = [0; 2];
#[no_mangle]
pub static mut yRo: [i16; 2] = [0; 2];
#[no_mangle]
pub static mut nRow: [i16; 2] = [0; 2];
#[no_mangle]
pub static mut nK: [i16; 2] = [0; 2];
extern "C" {
    fn ProcessCommands(id: u16);
    fn DisplayError(n: i16);
    fn GetKey(x: u16, y: u16) -> i16;
    fn calc_key_index(id: u32) -> i32;
    fn calc_key_color(i: i32) -> i32;
    fn calc_layout(mode: i32, width: i32, font_height: i32);
    static mut nPendingError: i16;
    static mut nLastCom: i16;
}
struct Host {
    strings: Vec<CString>,
    display: String,
    status: String,
    beeps: u32,
    width: u16,
}
static HOST: Mutex<Option<Host>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());
fn host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    f(HOST.lock().unwrap().as_mut().expect("calculator session"))
}
pub struct Resources {
    strings: Vec<CString>,
    title: String,
    width: u16,
}
impl Resources {
    pub fn read(rc: &Path, dlg: &Path) -> Result<Self> {
        let txt = std::fs::read_to_string(rc)?;
        if txt.len() > 1024 * 1024 {
            return Err("resource limit".into());
        }
        let mut strings: Vec<_> = (0..78).map(|_| CString::new("").unwrap()).collect();
        for line in txt.lines() {
            let Some((lhs, rhs)) = line.trim().split_once(',') else {
                continue;
            };
            let idx = if let Some(n) = lhs.strip_prefix("IDS_FIRSTKEY+") {
                n.parse::<usize>().ok().filter(|i| *i <= 60)
            } else if let Some(n) = lhs.strip_prefix("IDS_MODES+") {
                n.parse::<usize>().ok().filter(|i| *i <= 5).map(|i| i + 61)
            } else if let Some(n) = lhs.strip_prefix("IDS_ERRORS+") {
                n.parse::<usize>().ok().filter(|i| *i <= 4).map(|i| i + 67)
            } else if lhs == "IDS_CALC" {
                Some(76)
            } else {
                None
            };
            let Some(i) = idx else { continue };
            let Some((_, v)) = rhs.split_once('"') else {
                continue;
            };
            let Some((v, _)) = v.split_once('"') else {
                continue;
            };
            strings[i] = CString::new(v)?;
        }
        if strings[..72].iter().any(|s| s.as_bytes().is_empty())
            || strings[76].as_bytes().is_empty()
        {
            return Err("incomplete original Calculator string table".into());
        }
        let dialog = win31_linux::dialog::read_dialog(dlg, "SC")?;
        let w = dialog.rect.w.checked_mul(2).ok_or("dialog width")?;
        if !(240..=800).contains(&w) {
            return Err("unexpected Calculator dialog dimensions".into());
        }
        Ok(Self {
            strings,
            title: dialog.caption,
            width: w,
        })
    }
}
#[no_mangle]
pub extern "C" fn SetBox(_: u16, _: i32) {}
#[no_mangle]
pub extern "C" fn SetRadix(_: u16) {} // unsupported radix changes are blocked
#[no_mangle]
pub extern "C" fn StatFunctions(_: u16) {}
#[no_mangle]
pub extern "C" fn EnableToggles(_: i32) {}
#[no_mangle]
pub extern "C" fn SetStat(_: i32) {}
#[no_mangle]
pub extern "C" fn ShowExponent(_: i16) -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn MessageBeep(_: i32) -> i32 {
    host(|h| h.beeps += 1);
    1
}
#[no_mangle]
pub extern "C" fn SetFocus(_: i32) -> i32 {
    1
}
#[no_mangle]
pub extern "C" fn CheckRadioButton(_: i32, _: i32, _: i32, _: i32) -> i32 {
    1
}
#[no_mangle]
pub unsafe extern "C" fn SetDlgItemText(_: i32, id: i32, p: *const c_char) -> i32 {
    if p.is_null() {
        return 0;
    }
    let txt = CStr::from_ptr(p).to_string_lossy().into_owned();
    let display_id = 413 + i32::from(nCalc);
    host(|h| {
        if id == display_id {
            h.display = txt
        } else {
            h.status = txt
        }
    });
    1
}
#[no_mangle]
pub unsafe extern "C" fn lstrlen(p: *const c_char) -> i32 {
    if p.is_null() {
        0
    } else {
        CStr::from_ptr(p).to_bytes().len() as i32
    }
}
#[no_mangle]
pub unsafe extern "C" fn lstrcpy(p: *mut c_char, q: *const c_char) -> *mut c_char {
    let b = CStr::from_ptr(q).to_bytes_with_nul();
    std::ptr::copy(b.as_ptr(), p as *mut u8, b.len());
    p
}
#[no_mangle]
pub unsafe extern "C" fn lstrcat(p: *mut c_char, q: *const c_char) -> *mut c_char {
    lstrcpy(p.add(lstrlen(p) as usize), q);
    p
}
#[no_mangle]
pub unsafe extern "C" fn itoa(n: i32, p: *mut c_char, _: i32) -> *mut c_char {
    let v = n.to_string();
    std::ptr::copy_nonoverlapping(v.as_ptr(), p as *mut u8, v.len());
    *p.add(v.len()) = 0;
    p
}
#[no_mangle]
pub extern "C" fn MenuFunctions(id: u16) {
    let mode = match id {
        305 => 0,
        306 => 1,
        _ => return,
    };
    let width = host(|h| h.width);
    unsafe {
        calc_layout(
            mode,
            i32::from(if mode == 1 { width * 13 / 24 } else { width }),
            16,
        );
    }
}
#[no_mangle]
pub extern "C" fn DisplayNum() {
    let (n, decimal, digits, exp) = unsafe { (fpNum, bDecp != 0, nDecNum, bFE != 0) };
    if !n.is_finite() {
        unsafe { DisplayError(if n.is_nan() { 1 } else { 3 }) };
        return;
    }
    let mut t = if exp || n.abs() >= 1e15 || (n != 0. && n.abs() < 1e-8) {
        format!("{n:.10e}")
    } else if decimal && digits > 0 && digits <= 12 {
        format!("{n:.p$}", p = (digits - 1) as usize)
    } else {
        format!("{n:.12}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    if t.is_empty() || t == "-0" {
        t = "0".into()
    }
    unsafe {
        let ptr = std::ptr::addr_of_mut!(szfpNum).cast::<c_char>();
        std::ptr::write_bytes(ptr, 0, 50);
        std::ptr::copy_nonoverlapping(t.as_ptr(), ptr as *mut u8, t.len().min(49));
    }
    host(|h| h.display = t);
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub value: f64,
    pub display: String,
    pub error: Option<i16>,
    pub memory: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub id: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub index: usize,
    pub color: i32,
}
pub struct Session {
    _guard: std::sync::MutexGuard<'static, ()>,
    width: u16,
    title: String,
    presses: usize,
}
impl Session {
    pub fn new(res: Resources, scientific: bool) -> Result<Self> {
        let guard = SERIAL.lock().unwrap();
        let width = res.width;
        let title = res.title;
        *HOST.lock().unwrap() = Some(Host {
            strings: res.strings,
            display: "0".into(),
            status: String::new(),
            beeps: 0,
            width,
        });
        let mut session = Self {
            _guard: guard,
            width,
            title,
            presses: 0,
        };
        unsafe {
            host(|h| {
                let p = std::ptr::addr_of_mut!(rgpsz).cast::<*const c_char>();
                for (i, s) in h.strings.iter().enumerate() {
                    p.add(i).write(s.as_ptr());
                }
            });
            fpNum = 0.;
            fpLastNum = 0.;
            fpMem = 0.;
            nRadix = 10;
            nTrig = 0;
            nDecMode = 0;
            nHexMode = 0;
            nNumZeros = 0;
            nLastCom = 0;
            nPendingError = 0;
            bError = 0;
            bInv = 0;
            bHyp = 0;
            bDecp = 0;
            bFE = 0;
            calc_layout(
                if scientific { 0 } else { 1 },
                i32::from(if scientific { width } else { width * 13 / 24 }),
                16,
            );
        }
        session.press(81)?;
        Ok(session)
    }
    pub fn is_scientific(&self) -> bool {
        unsafe { nCalc == 0 }
    }
    pub fn dimensions(&self) -> (u16, u16) {
        if self.is_scientific() {
            (self.width, 316)
        } else {
            (self.width * 13 / 24, 224)
        }
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn press(&mut self, id: u16) -> Result<Snapshot> {
        let standard = matches!(id,48..=57|80..=83|85|90..=93|103|106|108|111..=115|305|306);
        let science =
            self.is_scientific() && matches!(id,94..=96|98..=102|104..=105|107|109..=110|125..=129);
        if !standard && !science {
            return Err(format!("unsupported command {id}").into());
        }
        if id == 81 {
            self.presses = 0
        } else {
            self.presses += 1;
            if self.presses > 4096 {
                return Err("press Clear before continuing".into());
            }
        }
        unsafe {
            ProcessCommands(id);
            if bError == 0 && !fpNum.is_finite() {
                DisplayError(if fpNum.is_nan() { 1 } else { 3 });
            }
        }
        Ok(self.snapshot())
    }
    pub fn snapshot(&self) -> Snapshot {
        let (value, error, memory) = unsafe {
            (
                fpNum,
                if bError != 0 {
                    Some(nPendingError)
                } else {
                    None
                },
                fpMem,
            )
        };
        Snapshot {
            value,
            error,
            memory,
            display: host(|h| h.display.clone()),
        }
    }
    pub fn hit(&self, x: u16, y: u16) -> Option<u16> {
        let (w, h) = self.dimensions();
        if x >= w || y >= h {
            return None;
        }
        let id = unsafe { GetKey(x, y) };
        if id > 0 {
            Some(id as u16)
        } else {
            None
        }
    }
    pub fn keys(&self) -> Vec<Key> {
        let (w, h) = self.dimensions();
        let mut map: BTreeMap<u16, (u16, u16, u16, u16)> = BTreeMap::new();
        for y in 0..h {
            for x in 0..w {
                if let Some(id) = self.hit(x, y) {
                    let e = map.entry(id).or_insert((x, y, x, y));
                    e.0 = e.0.min(x);
                    e.1 = e.1.min(y);
                    e.2 = e.2.max(x);
                    e.3 = e.3.max(y);
                }
            }
        }
        map.into_iter()
            .filter_map(|(id, (x, y, r, b))| {
                let idx = unsafe { calc_key_index(id.into()) };
                if idx < 0 {
                    return None;
                }
                Some(Key {
                    id,
                    x,
                    y,
                    w: r - x + 1,
                    h: b - y + 1,
                    index: idx as usize,
                    color: unsafe { calc_key_color(idx) },
                })
            })
            .collect()
    }
    pub fn label(&self, k: &Key) -> String {
        host(|h| h.strings[k.index].to_string_lossy().into_owned())
    }
    pub fn memory_status(&self) -> String {
        host(|h| h.status.clone())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            std::ptr::write_bytes(std::ptr::addr_of_mut!(rgpsz).cast::<*const c_char>(), 0, 78);
        }
        HOST.lock().unwrap().take();
    }
}
pub fn key_command(b: u8) -> Option<u16> {
    Some(match b {
        b'0'..=b'9' => u16::from(b),
        b'+' => 92,
        b'-' => 93,
        b'*' => 91,
        b'/' => 90,
        b'=' => 111,
        b'.' => 85,
        b'!' => 80,
        b'c' | b'C' => 81,
        b'%' => 108,
        b'\x08' => 83,
        _ => return None,
    })
}
fn run_keys(s: &mut Session, keys: &[u16]) -> Result<Snapshot> {
    let mut r = s.snapshot();
    for &k in keys {
        r = s.press(k)?;
    }
    Ok(r)
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "expected {b}, got {a}")
}
pub fn proof(res: Resources) -> Result<()> {
    let mut s = Session::new(res, false)?;
    let k = s.keys();
    assert_eq!(k.len(), 27);
    for key in &k {
        assert_eq!(s.hit(key.x + key.w / 2, key.y + key.h / 2), Some(key.id));
    }
    close(
        run_keys(&mut s, &[b'1' as u16, b'2' as u16, 92, 51, 111])?.value,
        15.,
    );
    close(s.press(111)?.value, 18.);
    close(run_keys(&mut s, &[81, 50, 85, 53, 91, 52, 111])?.value, 10.);
    close(run_keys(&mut s, &[81, 57, 103])?.value, 3.);
    close(run_keys(&mut s, &[81, 52, 106])?.value, 0.25);
    let err = run_keys(&mut s, &[81, 57, 90, 48, 111])?;
    assert_eq!(err.error, Some(0));
    assert!(!err.display.is_empty());
    assert!(s.press(81)?.error.is_none());
    let recalled = run_keys(&mut s, &[55, 114, 81, 113])?;
    close(recalled.value, 7.);
    close(recalled.memory, 7.);
    s.press(305)?;
    assert!(s.is_scientific());
    assert_eq!(s.keys().len(), 58);
    close(run_keys(&mut s, &[81, 50, 92, 51, 91, 52, 111])?.value, 14.);
    close(run_keys(&mut s, &[81, 53, 105])?.value, 120.);
    close(run_keys(&mut s, &[81, 51, 48, 98])?.value, 0.5);
    close(run_keys(&mut s, &[81, 50, 95, 51, 111])?.value, 8.);
    println!("CALC_ORIGINAL_COMMAND_ARITHMETIC_OK cases=12 standard_keys=27 scientific_keys=58");
    Ok(())
}

pub fn run_x11(
    mut session: Session,
    menu: win31_linux::resource::Menu,
    dialog: win31_linux::dialog::Dialog,
    smoke: bool,
) -> Result<()> {
    use win31_linux::model::{Action, State, BAR_H};
    use x11rb::{
        connection::Connection,
        protocol::{xproto::*, Event},
        wrapper::ConnectionExt as _,
    };
    extern "C" {
        fn calc_color(i: i32) -> u32;
    }
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let font = c.generate_id()?;
    let (mut w, mut body_h) = session.dimensions();
    let mut keys = session.keys();
    let bg = screen.white_pixel;
    let ink = screen.black_pixel;
    let gray = c
        .alloc_color(screen.default_colormap, 0xc000, 0xc000, 0xc000)?
        .reply()?
        .pixel;
    let shadow = c
        .alloc_color(screen.default_colormap, 0x8000, 0x8000, 0x8000)?
        .reply()?
        .pixel;
    let mut colors = [ink; 8];
    for (i, col) in colors.iter_mut().enumerate() {
        let clr = unsafe { calc_color(i as i32) };
        *col = c
            .alloc_color(
                screen.default_colormap,
                (clr & 255) as u16 * 257,
                ((clr >> 8) & 255) as u16 * 257,
                ((clr >> 16) & 255) as u16 * 257,
            )?
            .reply()?
            .pixel;
    }
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        screen.root,
        0,
        0,
        w,
        body_h + BAR_H,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(gray).event_mask(
            EventMask::EXPOSURE
                | EventMask::KEY_PRESS
                | EventMask::BUTTON_PRESS
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(
        gc,
        win,
        &CreateGCAux::new().font(font).foreground(ink).background(bg),
    )?
    .check()?;
    let protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[delete])?;
    c.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        session.title().as_bytes(),
    )?;
    c.map_window(win)?.check()?;
    let mut state = State::new(menu);
    let fill = |x: i16, y: i16, w: u16, h: u16, col: u32| -> Result<()> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        c.change_gc(gc, &ChangeGCAux::new().foreground(col))?;
        c.poly_fill_rectangle(
            win,
            gc,
            &[Rectangle {
                x,
                y,
                width: w,
                height: h,
            }],
        )?;
        Ok(())
    };
    let outline = |x: i16, y: i16, w: u16, h: u16, col: u32| -> Result<()> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        c.change_gc(gc, &ChangeGCAux::new().foreground(col))?;
        c.poly_rectangle(
            win,
            gc,
            &[Rectangle {
                x,
                y,
                width: w - 1,
                height: h - 1,
            }],
        )?;
        Ok(())
    };
    let text = |x: i16, y: i16, s: &str, fg: u32, bg: u32| -> Result<()> {
        let t: Vec<_> = s
            .bytes()
            .take(200)
            .map(|b| if (32..=126).contains(&b) { b } else { b'?' })
            .collect();
        c.change_gc(gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
        c.image_text8(win, gc, x, y, &t)?;
        Ok(())
    };
    let draw = |s: &Session, keys: &[Key], state: &State, w: u16, h: u16| -> Result<()> {
        fill(0, 0, w, h + BAR_H, gray)?;
        let a = if s.is_scientific() { 94 * 2 } else { 22 * 2 };
        let b = if s.is_scientific() { 235 * 2 } else { 122 * 2 };
        let r = (b as u16).min(w.saturating_sub(4));
        fill(a, BAR_H as i16 + 8, r.saturating_sub(a as u16), 28, bg)?;
        outline(a, BAR_H as i16 + 8, r.saturating_sub(a as u16), 28, ink)?;
        let d = s.snapshot();
        let max = (r.saturating_sub(a as u16 + 6) / 6) as usize;
        let t = d.display.chars().take(max).collect::<String>();
        text(
            (r as i16 - t.len() as i16 * 6 - 3).max(a + 2),
            BAR_H as i16 + 26,
            &t,
            ink,
            bg,
        )?;
        text(6, BAR_H as i16 + 26, &s.memory_status(), ink, gray)?;
        for k in keys {
            let x = k.x as i16;
            let y = k.y as i16 + BAR_H as i16;
            fill(
                x + 1,
                y + 1,
                k.w.saturating_sub(2),
                k.h.saturating_sub(2),
                bg,
            )?;
            outline(x, y, k.w, k.h, shadow)?;
            outline(
                x + 1,
                y + 1,
                k.w.saturating_sub(3),
                k.h.saturating_sub(3),
                ink,
            )?;
            let label = s.label(k);
            let fg = colors.get(k.color as usize).copied().unwrap_or(ink);
            text(
                x + (k.w as i16 - label.len() as i16 * 6).max(0) / 2,
                y + k.h as i16 / 2 + 4,
                &label,
                fg,
                bg,
            )?;
        }
        if s.is_scientific() {
            for ctl in &dialog.controls {
                let Ok(id) = ctl.id.parse::<u16>() else {
                    continue;
                };
                if !(121..=129).contains(&id) {
                    continue;
                }
                let x = ctl.rect.x * 2;
                let y = ctl.rect.y * 2 + BAR_H as i16;
                let label = if (127..=129).contains(&id) {
                    host(|h| {
                        h.strings[(id - 127 + 64) as usize]
                            .to_string_lossy()
                            .into_owned()
                    })
                } else {
                    ctl.label.clone()
                };
                outline(x, y + 2, 12, 12, ink)?;
                let on = unsafe {
                    match id {
                        123 => true,
                        125 => bInv != 0,
                        126 => bHyp != 0,
                        127..=129 => nTrig == id as i16 - 127,
                        _ => false,
                    }
                };
                if on {
                    fill(x + 3, y + 5, 6, 6, ink)?;
                }
                text(x + 16, y + 12, &label, ink, gray)?;
            }
        }
        for r in state.bars() {
            text(r.area.x + 4, 17, &r.label, ink, gray)?;
        }
        for menu in state.panels() {
            for r in menu {
                fill(r.area.x, r.area.y, r.area.w, r.area.h, gray)?;
                if r.separator {
                    fill(
                        r.area.x + 4,
                        r.area.y + 3,
                        r.area.w.saturating_sub(8),
                        1,
                        ink,
                    )?;
                } else {
                    text(r.area.x + 4, r.area.y + 17, &r.label, ink, gray)?;
                }
            }
        }
        c.flush()?;
        Ok(())
    };
    if smoke {
        run_keys(&mut session, &[81, 55, 91, 56, 111])?;
        draw(&session, &keys, &state, w, body_h)?;
        let a = c
            .get_image(
                ImageFormat::Z_PIXMAP,
                win,
                0,
                0,
                w,
                body_h + BAR_H,
                u32::MAX,
            )?
            .reply()?
            .data;
        session.press(81)?;
        draw(&session, &keys, &state, w, body_h)?;
        let b = c
            .get_image(
                ImageFormat::Z_PIXMAP,
                win,
                0,
                0,
                w,
                body_h + BAR_H,
                u32::MAX,
            )?
            .reply()?
            .data;
        if a == b {
            return Err("Calculator display failed to change".into());
        }
        println!(
            "CALC_ORIGINAL_X11_OK keys={} image_changed=true",
            keys.len()
        );
        c.destroy_window(win)?.check()?;
        return Ok(());
    }
    loop {
        draw(&session, &keys, &state, w, body_h)?;
        let mut cmd = None;
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::ButtonPress(e) => {
                let was_open = state.is_open();
                match state.click(e.event_x, e.event_y) {
                    Action::Command(v) => {
                        cmd = match v.as_str() {
                            "IDM_SC" => Some(305),
                            "IDM_SSC" => Some(306),
                            _ => None,
                        }
                    }
                    Action::None if !was_open && e.event_x >= 0 && e.event_y >= BAR_H as i16 => {
                        let x = e.event_x as u16;
                        let y = e.event_y as u16 - BAR_H;
                        cmd = session.hit(x, y);
                        if cmd.is_none() && session.is_scientific() {
                            cmd = dialog.controls.iter().find_map(|ctl| {
                                let id = ctl.id.parse::<u16>().ok()?;
                                if !(125..=129).contains(&id) {
                                    return None;
                                }
                                let r = &ctl.rect;
                                if x as i32 >= i32::from(r.x) * 2
                                    && (x as i32) < i32::from(r.x) * 2 + i32::from(r.w) * 2
                                    && y as i32 >= i32::from(r.y) * 2
                                    && (y as i32) < i32::from(r.y) * 2 + i32::from(r.h) * 2
                                {
                                    Some(id)
                                } else {
                                    None
                                }
                            })
                        }
                    }
                    _ => {}
                }
            }
            Event::KeyPress(e) => {
                let syms = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                let i = if e.state.contains(KeyButMask::SHIFT) {
                    1
                } else {
                    0
                };
                let k = *syms.get(i).or(syms.first()).unwrap_or(&0);
                cmd = match k {
                    0xff1b => Some(81),
                    0xff08 => Some(83),
                    0xff0d => Some(111),
                    0xffff => Some(82),
                    0..=127 => key_command(k as u8),
                    _ => None,
                };
            }
            _ => {}
        }
        if let Some(id) = cmd {
            let before = session.is_scientific();
            match session.press(id) {
                Ok(s) => println!("CALC_RESULT {}", s.display),
                Err(_) => {}
            }
            if before != session.is_scientific() {
                (w, body_h) = session.dimensions();
                keys = session.keys();
                c.configure_window(
                    win,
                    &ConfigureWindowAux::new()
                        .width(u32::from(w))
                        .height(u32::from(body_h + BAR_H)),
                )?;
            }
        }
    }
}
