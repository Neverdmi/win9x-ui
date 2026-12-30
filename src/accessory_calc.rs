//! Independent Rust calculator engine and historic resources.
use std::error::Error;
use std::{ffi::CString, path::Path};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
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
    resources: Resources,
    scientific: bool,
    value: f64,
    memory: f64,
    error: Option<i16>,
    entry: Option<String>,
    operators: Vec<u16>,
    operands: Vec<f64>,
    awaiting: bool,
    repeat: Option<(u16, f64)>,
    trig: u16,
    inverse: bool,
    hyperbolic: bool,
    scientific_notation: bool,
    presses: usize,
}
impl Session {
    pub fn new(res: Resources, scientific: bool) -> Result<Self> {
        Ok(Self {
            resources: res,
            scientific,
            value: 0.,
            memory: 0.,
            error: None,
            entry: None,
            operators: vec![],
            operands: vec![],
            awaiting: false,
            repeat: None,
            trig: 127,
            inverse: false,
            hyperbolic: false,
            scientific_notation: false,
            presses: 0,
        })
    }
    pub fn is_scientific(&self) -> bool {
        self.scientific
    }
    pub fn dimensions(&self) -> (u16, u16) {
        if self.scientific {
            (self.resources.width, 316)
        } else {
            (self.resources.width * 13 / 24, 224)
        }
    }
    pub fn title(&self) -> &str {
        &self.resources.title
    }
    fn clear(&mut self) {
        self.value = 0.;
        self.error = None;
        self.entry = None;
        self.operators.clear();
        self.operands.clear();
        self.repeat = None;
        self.awaiting = false;
        self.inverse = false;
        self.hyperbolic = false;
        self.presses = 0;
    }
    fn priority(&self, op: u16) -> u8 {
        if !self.scientific {
            1
        } else {
            match op {
                95 => 3,
                90 | 91 | 94 => 2,
                _ => 1,
            }
        }
    }
    fn apply(op: u16, a: f64, b: f64) -> std::result::Result<f64, i16> {
        let v = match op {
            90 if b == 0. => return Err(0),
            90 => a / b,
            91 => a * b,
            92 => a + b,
            93 => a - b,
            94 if b == 0. => return Err(0),
            94 => a % b,
            95 => a.powf(b),
            _ => return Err(2),
        };
        if v.is_nan() {
            Err(1)
        } else if !v.is_finite() {
            Err(3)
        } else {
            Ok(v)
        }
    }
    fn reduce(&mut self) -> std::result::Result<(), i16> {
        let op = self.operators.pop().ok_or(2i16)?;
        let b = self.operands.pop().ok_or(2i16)?;
        let a = self.operands.pop().ok_or(2i16)?;
        let v = Self::apply(op, a, b)?;
        self.operands.push(v);
        self.value = v;
        Ok(())
    }
    fn binary(&mut self, op: u16) -> std::result::Result<(), i16> {
        if self.awaiting && !self.operators.is_empty() {
            *self.operators.last_mut().unwrap() = op;
            return Ok(());
        }
        self.operands.push(self.value);
        while self
            .operators
            .last()
            .is_some_and(|&p| self.priority(p) >= self.priority(op))
        {
            self.reduce()?;
        }
        self.operators.push(op);
        self.entry = None;
        self.awaiting = true;
        self.repeat = None;
        Ok(())
    }
    fn equals(&mut self) -> std::result::Result<(), i16> {
        if self.operators.is_empty() {
            if let Some((op, b)) = self.repeat {
                self.value = Self::apply(op, self.value, b)?;
            }
        } else {
            let op = *self.operators.last().unwrap();
            let b = self.value;
            self.operands.push(b);
            while !self.operators.is_empty() {
                self.reduce()?;
            }
            self.value = self.operands.pop().unwrap_or(b);
            self.repeat = Some((op, b));
        }
        self.entry = None;
        self.awaiting = false;
        Ok(())
    }
    fn typed(&mut self, ch: char) {
        if self.entry.is_none() {
            self.entry = Some(String::new());
            self.repeat = None;
        }
        self.awaiting = false;
        let s = self.entry.as_mut().unwrap();
        if ch == '.' {
            if s.contains('.') {
                return;
            }
            if s.is_empty() {
                s.push('0');
            }
        }
        if s.len() >= 16 {
            return;
        }
        if s == "0" && ch != '.' {
            s.clear();
        }
        s.push(ch);
        if let Ok(v) = s.parse::<f64>() {
            self.value = v;
        }
    }
    fn unary(&mut self, op: u16) -> std::result::Result<(), i16> {
        let x = self.value;
        let inv = self.inverse;
        self.inverse = false;
        let to_rad = match self.trig {
            128 => 1.,
            129 => std::f64::consts::PI / 200.,
            _ => std::f64::consts::PI / 180.,
        };
        let v = match op {
            96 => x.trunc(),
            98..=100 => match (op, self.hyperbolic, inv) {
                (98, false, false) => (x * to_rad).sin(),
                (99, false, false) => (x * to_rad).cos(),
                (100, false, false) => (x * to_rad).tan(),
                (98, false, true) => x.asin() / to_rad,
                (99, false, true) => x.acos() / to_rad,
                (100, false, true) => x.atan() / to_rad,
                (98, true, false) => x.sinh(),
                (99, true, false) => x.cosh(),
                (100, true, false) => x.tanh(),
                (98, true, true) => x.asinh(),
                (99, true, true) => x.acosh(),
                _ => x.atanh(),
            },
            101 => {
                if inv {
                    x.exp()
                } else {
                    x.ln()
                }
            }
            102 => {
                if inv {
                    10f64.powf(x)
                } else {
                    x.log10()
                }
            }
            103 => {
                if self.scientific && !inv {
                    x * x
                } else {
                    x.sqrt()
                }
            }
            104 => {
                if inv {
                    x.cbrt()
                } else {
                    x * x * x
                }
            }
            105 => {
                if x < 0. || x.fract() != 0. {
                    return Err(1);
                }
                if x > 170. {
                    return Err(3);
                }
                (1..=x as u32).fold(1., |a, b| a * f64::from(b))
            }
            106 => {
                if x == 0. {
                    return Err(0);
                }
                1. / x
            }
            107 => {
                let a = x.abs();
                let d = a.floor();
                let f = (a - d) * if inv { 100. } else { 60. };
                let m = f.floor();
                let sec = (f - m) * if inv { 100. } else { 60. };
                x.signum()
                    * (if inv {
                        d + m / 60. + sec / 3600.
                    } else {
                        d + m / 100. + sec / 10000.
                    })
            }
            108 => {
                if matches!(self.operators.last(), Some(92 | 93)) {
                    self.operands.last().copied().unwrap_or(0.) * x / 100.
                } else {
                    x / 100.
                }
            }
            110 => std::f64::consts::PI,
            _ => return Err(2),
        };
        if v.is_nan() {
            return Err(1);
        }
        if !v.is_finite() {
            return Err(3);
        }
        self.value = v;
        self.entry = None;
        self.awaiting = false;
        Ok(())
    }
    pub fn press(&mut self, id: u16) -> Result<Snapshot> {
        let standard = matches!(id,48..=57|80..=83|85|90..=93|103|106|108|111..=115|305|306);
        let science =
            self.scientific && matches!(id,94..=96|98..=102|104..=105|107|109..=110|125..=129);
        if !standard && !science {
            return Err(format!("unsupported command {id}").into());
        }
        if id == 81 {
            self.clear();
            return Ok(self.snapshot());
        }
        if self.error.is_some() {
            return Ok(self.snapshot());
        }
        self.presses += 1;
        if self.presses > 4096 {
            return Err("press Clear before continuing".into());
        }
        let result = match id {
            48..=57 | 85 => {
                self.typed(if id == 85 { '.' } else { char::from(id as u8) });
                Ok(())
            }
            80 => {
                self.value = -self.value;
                if let Some(s) = &mut self.entry {
                    if s.starts_with('-') {
                        s.remove(0);
                    } else {
                        s.insert(0, '-');
                    }
                }
                Ok(())
            }
            82 => {
                self.value = 0.;
                self.entry = None;
                self.awaiting = false;
                Ok(())
            }
            83 => {
                if let Some(s) = &mut self.entry {
                    s.pop();
                    if s.is_empty() || s == "-" {
                        *s = "0".into()
                    }
                    self.value = s.parse().unwrap_or(0.);
                }
                Ok(())
            }
            90..=95 => self.binary(id),
            111 => self.equals(),
            112 => {
                self.memory = 0.;
                Ok(())
            }
            113 => {
                self.value = self.memory;
                self.entry = None;
                self.awaiting = false;
                Ok(())
            }
            114 => {
                self.memory = self.value;
                Ok(())
            }
            115 => {
                let m = self.memory + self.value;
                if m.is_finite() {
                    self.memory = m;
                    Ok(())
                } else {
                    Err(3)
                }
            }
            109 => {
                self.scientific_notation = !self.scientific_notation;
                Ok(())
            }
            125 => {
                self.inverse = !self.inverse;
                Ok(())
            }
            126 => {
                self.hyperbolic = !self.hyperbolic;
                Ok(())
            }
            127..=129 => {
                self.trig = id;
                Ok(())
            }
            305 | 306 => {
                self.scientific = id == 305;
                Ok(())
            }
            _ => self.unary(id),
        };
        if let Err(e) = result {
            self.error = Some(e);
        }
        Ok(self.snapshot())
    }
    pub fn snapshot(&self) -> Snapshot {
        let display = if let Some(err) = self.error {
            self.resources.strings[(67 + err) as usize]
                .to_string_lossy()
                .into_owned()
        } else if let Some(s) = &self.entry {
            s.clone()
        } else if self.scientific_notation
            || self.value.abs() >= 1e15
            || (self.value != 0. && self.value.abs() < 1e-8)
        {
            format!("{:.10e}", self.value)
        } else {
            let t = format!("{:.12}", self.value);
            let t = t.trim_end_matches('0').trim_end_matches('.');
            if t == "-0" {
                "0".into()
            } else {
                t.into()
            }
        };
        Snapshot {
            value: self.value,
            display,
            error: self.error,
            memory: self.memory,
        }
    }
    pub fn hit(&self, x: u16, y: u16) -> Option<u16> {
        self.keys()
            .iter()
            .find(|k| x >= k.x && x < k.x + k.w && y >= k.y && y < k.y + k.h)
            .map(|k| k.id)
    }
    pub fn keys(&self) -> Vec<Key> {
        // Historic resource-label order. Data rather than imported program logic.
        const IDS: [u16; 61] = [
            84, 117, 118, 119, 120, 109, 107, 98, 99, 100, 40, 116, 95, 104, 103, 41, 101, 102,
            105, 106, 112, 113, 114, 115, 110, 55, 52, 49, 48, 65, 56, 53, 50, 80, 66, 57, 54, 51,
            85, 67, 90, 91, 93, 92, 68, 94, 87, 89, 103, 108, 106, 111, 69, 86, 88, 97, 96, 70, 81,
            82, 83,
        ];
        let (w, _) = self.dimensions();
        let cols = if self.scientific { 11 } else { 6 };
        let rows = if self.scientific { 5 } else { 4 };
        let kw = (w - 12 - (cols - 1) * 4) / cols;
        let left = (w - (cols * kw + (cols - 1) * 4)) / 2;
        let regular: Vec<usize> = if self.scientific {
            (0..58).filter(|i| !(48..=50).contains(i)).collect()
        } else {
            (20..58)
                .filter(|i| matches!(i,20..=23|25..=28|30..=33|35..=38|40..=43|48..=51))
                .collect()
        };
        let mut out = Vec::new();
        for (n, i) in regular.into_iter().enumerate() {
            let row = n as u16 % rows;
            let col = n as u16 / rows;
            let color = match i {
                20..=23 => 4,
                25..=38 | 24 | 39 | 44 | 52 | 57 => 2,
                40..=43 | 45..=47 | 51 | 53..=56 => 0,
                0..=4 => 2,
                10 | 15 => 7,
                _ => 1,
            };
            out.push(Key {
                id: IDS[i],
                x: left + col * (kw + 4),
                y: if self.scientific { 108 } else { 72 } + row * 32,
                w: kw,
                h: 28,
                index: i,
                color,
            });
        }
        let top_width = kw * 2 + 4;
        for (n, i) in [83u16, 82, 81].into_iter().enumerate() {
            let index = if i == 81 {
                58
            } else if i == 82 {
                59
            } else {
                60
            };
            out.push(Key {
                id: i,
                x: w - 6 - (3 - n as u16) * (top_width + 4) + 4,
                y: if self.scientific { 76 } else { 40 },
                w: top_width,
                h: 28,
                index,
                color: 0,
            });
        }
        out
    }
    pub fn label(&self, k: &Key) -> String {
        self.resources.strings[k.index]
            .to_string_lossy()
            .into_owned()
    }
    pub fn memory_status(&self) -> String {
        if self.memory != 0. {
            "M".into()
        } else {
            String::new()
        }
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
    println!("CALC_RUST_COMMAND_ARITHMETIC_OK cases=12 standard_keys=27 scientific_keys=58");
    Ok(())
}

pub fn run_x11(
    mut session: Session,
    menu: win31_linux::resource::Menu,
    dialog: win31_linux::dialog::Dialog,
    smoke: bool,
) -> Result<()> {
    use win31_linux::{
        model::{Action, State, BAR_H},
        winmine_bitmap::{set_minimum_size, ClassicCanvas},
    };
    use x11rb::{
        connection::Connection,
        protocol::{xproto::*, Event},
        wrapper::ConnectionExt as _,
    };
    const PALETTE: [u32; 8] = [
        0x0000ff, 0x808000, 0xff0000, 0xff0000, 0xff00ff, 0x0000ff, 0xffffff, 0x000000,
    ];
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let font = c.generate_id()?;
    let (mut w, mut body_h) = session.dimensions();
    let (mut actual_w, mut actual_h) = (w, body_h + BAR_H);
    let mut canvas = ClassicCanvas::new(&c, screen.root, screen.root_depth, w, body_h + BAR_H)?;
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
        let clr = PALETTE[i];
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
    set_minimum_size(&c, win, w * 3 / 4, (body_h + BAR_H) * 3 / 4)?;
    c.map_window(win)?.check()?;
    let mut state = State::new(menu);
    let draw = |s: &Session,
                keys: &[Key],
                state: &State,
                w: u16,
                h: u16,
                canvas: &ClassicCanvas,
                actual_w: u16,
                actual_h: u16|
     -> Result<()> {
        let drawable = canvas.drawable();
        let fill = |x: i16, y: i16, w: u16, h: u16, col: u32| -> Result<()> {
            if w == 0 || h == 0 {
                return Ok(());
            }
            c.change_gc(gc, &ChangeGCAux::new().foreground(col))?;
            c.poly_fill_rectangle(
                drawable,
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
                drawable,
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
            c.image_text8(drawable, gc, x, y, &t)?;
            Ok(())
        };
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
                    s.resources.strings[(id - 127 + 64) as usize]
                        .to_string_lossy()
                        .into_owned()
                } else {
                    ctl.label.clone()
                };
                outline(x, y + 2, 12, 12, ink)?;
                let on = match id {
                    123 => true,
                    125 => s.inverse,
                    126 => s.hyperbolic,
                    127..=129 => s.trig == id,
                    _ => false,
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
        canvas.present(&c, win, gc, actual_w, actual_h, gray)?;
        Ok(())
    };
    if smoke {
        run_keys(&mut session, &[81, 55, 91, 56, 111])?;
        draw(
            &session, &keys, &state, w, body_h, &canvas, actual_w, actual_h,
        )?;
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
        draw(
            &session, &keys, &state, w, body_h, &canvas, actual_w, actual_h,
        )?;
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
        println!("CALC_RUST_X11_OK keys={} image_changed=true", keys.len());
        c.destroy_window(win)?.check()?;
        return Ok(());
    }
    loop {
        draw(
            &session, &keys, &state, w, body_h, &canvas, actual_w, actual_h,
        )?;
        let mut cmd = None;
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::ConfigureNotify(e) if e.window == win => {
                actual_w = e.width;
                actual_h = e.height;
            }
            Event::ButtonPress(e) => {
                let Some((click_x, click_y)) = canvas
                    .viewport(actual_w, actual_h)
                    .logical(e.event_x, e.event_y)
                else {
                    state.close();
                    continue;
                };
                let was_open = state.is_open();
                match state.click(click_x, click_y) {
                    Action::Command(v) => {
                        cmd = match v.as_str() {
                            "IDM_SC" => Some(305),
                            "IDM_SSC" => Some(306),
                            _ => None,
                        }
                    }
                    Action::None if !was_open && click_x >= 0 && click_y >= BAR_H as i16 => {
                        let x = click_x as u16;
                        let y = click_y as u16 - BAR_H;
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
                let previous = (w, body_h + BAR_H);
                (w, body_h) = session.dimensions();
                keys = session.keys();
                canvas.set_size(&c, screen.root, w, body_h + BAR_H)?;
                let minimum = (w * 3 / 4, (body_h + BAR_H) * 3 / 4);
                set_minimum_size(&c, win, minimum.0, minimum.1)?;
                let desired = if (actual_w, actual_h) == previous {
                    (w, body_h + BAR_H)
                } else {
                    (actual_w.max(minimum.0), actual_h.max(minimum.1))
                };
                if desired != (actual_w, actual_h) {
                    c.configure_window(
                        win,
                        &ConfigureWindowAux::new()
                            .width(u32::from(desired.0))
                            .height(u32::from(desired.1)),
                    )?;
                }
            }
        }
    }
}
