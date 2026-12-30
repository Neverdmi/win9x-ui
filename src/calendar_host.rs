//! Rust native state/ABI for locally compiled original Windows Calendar.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{collections::BTreeMap, ptr, sync::Mutex};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    month: u16,
    day: u16,
    year: u16,
}
impl Date {
    pub fn new(year: u16, month: u16, day: u16) -> Option<Self> {
        if !(1980..=2099).contains(&year) || !(1..=12).contains(&month) || day == 0 {
            return None;
        }
        let mut d = Self {
            month: month - 1,
            day: day - 1,
            year: year - 1980,
        };
        if day as i32 > unsafe { CDaysMonth(&mut d) } {
            return None;
        }
        Some(d)
    }
    pub fn year(self) -> u16 {
        self.year + 1980
    }
    pub fn month(self) -> u16 {
        self.month + 1
    }
    pub fn day(self) -> u16 {
        self.day + 1
    }
    pub fn day_number(self) -> u16 {
        let mut d = self;
        unsafe { DtFromPd3(&mut d) }
    }
    pub fn from_number(d: u16) -> Option<Self> {
        if d > 0xab35 {
            return None;
        }
        let mut out = Self {
            month: 0,
            day: 0,
            year: 0,
        };
        unsafe { GetD3FromDt(d, &mut out) };
        Some(out)
    }
    pub fn days_in_month(self) -> u16 {
        let mut d = self;
        (unsafe { CDaysMonth(&mut d) }) as u16
    }
    pub fn weekday(self) -> u16 {
        let mut d = self;
        unsafe { GetWeekday(&mut d) }
    }
    pub fn parse(s: &str) -> Option<Self> {
        let v = s
            .split('-')
            .map(str::parse::<u16>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if v.len() != 3 {
            return None;
        }
        Self::new(v[0], v[1], v[2])
    }
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year(), self.month(), self.day())
    }
    pub fn today_utc() -> Self {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 86400;
        Self::from_number(n.saturating_sub(3652).min(0xab35) as u16).unwrap()
    }
}
const EPOCH: Date = Date {
    month: 0,
    day: 0,
    year: 0,
};
pub const TODAY_BIT: i32 = 64;
pub const MARK_BOX: i32 = 128;
pub const MARK_MASK: i32 = 128 | 256 | 512 | 1024 | 2048;
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Desc {
    dt: u16,
    marked: i32,
}

extern "C" {
    fn GetWeekday(d: *mut Date) -> u16;
    fn CDaysMonth(d: *mut Date) -> i32;
    fn DtFromPd3(d: *mut Date) -> u16;
    fn GetD3FromDt(dt: u16, d: *mut Date);
    fn ByteTo2Digs(d: u8, text: *mut u8);
    fn SetUpMonth();
    fn BuildMonthGrid();
    fn MapDayToRect(day: u16, r: *mut Rect);
    fn ShowMonthPrevNext(next: i32);
    fn MouseSelectDay(p: Point, dbl: i32);
    fn JumpDate(d: *mut Date);
    fn CmdMark();
}
// Exact C object linked only by the optional Calendar binary.
#[no_mangle]
static vrgcDaysMonth: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
#[no_mangle]
static mut vd3Sel: Date = EPOCH;
#[no_mangle]
static mut vd3Cur: Date = EPOCH;
#[no_mangle]
static mut vd3To: Date = EPOCH;
#[no_mangle]
static mut vwWeekdayFirst: u16 = 0;
#[no_mangle]
static mut vwDaySticky: u16 = 0;
#[no_mangle]
static mut vcDaysMonth: i32 = 0;
#[no_mangle]
static mut vcWeeksMonth: i32 = 0;
#[no_mangle]
static mut vrgbMonth: [i32; 56] = [0; 56];
#[no_mangle]
static mut vrgxcoGrid: [i32; 8] = [0; 8];
#[no_mangle]
static mut vrgycoGrid: [i32; 7] = [0; 7];
#[no_mangle]
static mut vcxWnd2B: i32 = 0;
#[no_mangle]
static mut vcxBorder: i32 = 1;
#[no_mangle]
static mut vcxVScrollBar: i32 = 0;
#[no_mangle]
static mut vcxHScrollBar: i32 = 0;
#[no_mangle]
static mut vcyWnd2BBot: i32 = 0;
#[no_mangle]
static mut vcyBorder: i32 = 1;
#[no_mangle]
static mut vcyHScrollBar: i32 = 0;
#[no_mangle]
static mut vcyWnd2B: i32 = 0;
#[no_mangle]
static mut vcyWnd2BTop: i32 = 0;
#[no_mangle]
static mut vmScrollMax: i32 = 0;
#[no_mangle]
static mut hmScrollMax: i32 = 0;
#[no_mangle]
static mut vmScrollPos: i32 = 0;
#[no_mangle]
static mut hmScrollPos: i32 = 0;
#[no_mangle]
static mut vcddUsed: i32 = 0;
#[no_mangle]
static mut vhwnd2B: u32 = 2;
#[no_mangle]
static mut vhwnd2A: u32 = 1;
#[no_mangle]
static mut vhwnd0: u32 = 0;
#[no_mangle]
static mut viMarkSymbol: i32 = 0;
#[no_mangle]
static mut vfDayMode: i32 = 0;
#[no_mangle]
static mut vfDirty: i32 = 0;
static LOCK: Mutex<()> = Mutex::new(());
static mut TABLE: *mut Desc = ptr::null_mut();
#[no_mangle]
unsafe extern "C" fn TddLock() -> *mut Desc {
    TABLE
}
#[no_mangle]
extern "C" fn TddUnlock() {}
#[no_mangle]
unsafe extern "C" fn FFetchTargetDate() -> i32 {
    i32::from(
        vd3To.month < 12 && vd3To.year <= 119 && vd3To.day < (CDaysMonth(&raw mut vd3To) as u16),
    )
}
// Original methods issue paint/focus notifications, and the native X11
// event loop redraws from the returned snapshot instead of using Win16 HWNDs.
#[no_mangle]
extern "C" fn SetScrollPos(_: u32, _: i32, pos: i32, _: i32) -> i32 {
    pos
}
#[no_mangle]
extern "C" fn InvalidateRect(_: u32, _: *mut Rect, _: i32) -> i32 {
    1
}
#[no_mangle]
extern "C" fn UpdateWindow(_: u32) -> i32 {
    1
}
#[no_mangle]
extern "C" fn SetNotesEc() {}
#[no_mangle]
extern "C" fn DispDate(_: u32, _: *mut Date) {}
#[no_mangle]
extern "C" fn InvertDay(_: u32, _: u16) {}
#[no_mangle]
extern "C" fn PositionCaret() {}
#[no_mangle]
extern "C" fn CalGetDC(_: u32) -> u32 {
    1
}
#[no_mangle]
extern "C" fn ReleaseDC(_: u32, _: u32) -> i32 {
    1
}
#[no_mangle]
extern "C" fn GetFocus() -> u32 {
    2
}
#[no_mangle]
extern "C" fn CalSetFocus(_: u32) {}
#[no_mangle]
unsafe extern "C" fn DayMode(_: *mut Date) {
    vfDayMode = 1;
}
#[derive(Clone, Debug)]
pub struct Cell {
    pub day: u16,
    pub flags: i32,
    pub area: Rect,
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub selected: Date,
    pub weeks: i32,
    pub days: Vec<Cell>,
    pub columns: [i32; 8],
    pub rows: [i32; 7],
    pub day_mode: bool,
}
pub struct Calendar {
    selected: Date,
    today: Date,
    sticky: u16,
    marks: BTreeMap<u16, i32>,
    notes: BTreeMap<u16, String>,
    day_mode: bool,
}
impl Calendar {
    pub fn new(selected: Date, today: Date) -> Self {
        Self {
            selected,
            today,
            sticky: selected.day,
            marks: BTreeMap::new(),
            notes: BTreeMap::new(),
            day_mode: false,
        }
    }
    pub fn selected(&self) -> Date {
        self.selected
    }
    pub fn today(&self) -> Date {
        self.today
    }
    pub fn note(&self) -> &str {
        self.notes
            .get(&self.selected.day_number())
            .map(String::as_str)
            .unwrap_or("")
    }
    pub fn edit_note(&mut self, c: char) {
        let n = self.notes.entry(self.selected.day_number()).or_default();
        if c == '\u{8}' {
            n.pop();
        } else if (!c.is_control() || c == '\n') && n.len() < 4096 {
            n.push(c);
        }
    }
    pub fn set_day_mode(&mut self, value: bool) {
        self.day_mode = value;
    }
    fn run(&mut self, width: i32, height: i32, task: impl FnOnce()) -> Snapshot {
        assert!((140..=4096).contains(&width) && (120..=4096).contains(&height));
        let _guard = LOCK.lock().unwrap();
        let here = self.selected.day_number();
        let mut m = self.marks.clone();
        // CmdMark's original precondition: selected date already in table.
        m.entry(here).or_insert(0);
        let mut dd = m
            .iter()
            .map(|(dt, marked)| Desc {
                dt: *dt,
                marked: *marked,
            })
            .collect::<Vec<_>>();
        unsafe {
            TABLE = dd.as_mut_ptr();
            vcddUsed = dd.len() as i32;
            vd3Sel = self.selected;
            vd3Cur = self.today();
            vd3To = self.selected;
            vwDaySticky = self.sticky;
            vcxWnd2B = width;
            vcyWnd2B = height;
            vcyWnd2BBot = height;
            vcyWnd2BTop = 0;
            vfDayMode = i32::from(self.day_mode);
            vfDirty = 0;
            SetUpMonth();
            BuildMonthGrid();
            task();
            SetUpMonth();
            BuildMonthGrid();
            self.selected = vd3Sel;
            self.sticky = vwDaySticky;
            self.day_mode = vfDayMode != 0;
            self.marks = dd
                .iter()
                .filter(|d| d.marked != 0)
                .map(|d| (d.dt, d.marked))
                .collect();
            let mut cells = Vec::new();
            for d in 0..vcDaysMonth {
                let mut area = Rect::default();
                MapDayToRect(d as u16, &mut area);
                cells.push(Cell {
                    day: d as u16 + 1,
                    flags: vrgbMonth[vwWeekdayFirst as usize + d as usize] & !31,
                    area,
                });
            }
            let snap = Snapshot {
                selected: self.selected,
                weeks: vcWeeksMonth,
                days: cells,
                columns: vrgxcoGrid,
                rows: vrgycoGrid,
                day_mode: self.day_mode,
            };
            TABLE = ptr::null_mut();
            vcddUsed = 0;
            snap
        }
    }
    pub fn snapshot(&mut self, w: i32, h: i32) -> Snapshot {
        self.run(w, h, || {})
    }
    pub fn next_month(&mut self, next: bool, w: i32, h: i32) -> Snapshot {
        self.run(w, h, || unsafe { ShowMonthPrevNext(i32::from(next)) })
    }
    pub fn select(&mut self, mut d: Date, w: i32, h: i32) -> Snapshot {
        self.run(w, h, || unsafe { JumpDate(&mut d) })
    }
    pub fn click(&mut self, x: i32, y: i32, double: bool, w: i32, h: i32) -> Snapshot {
        self.run(w, h, || unsafe {
            MouseSelectDay(Point { x, y }, i32::from(double))
        })
    }
    pub fn mark(&mut self, w: i32, h: i32) -> Snapshot {
        let old = self
            .marks
            .get(&self.selected.day_number())
            .copied()
            .unwrap_or(0);
        self.run(w, h, || unsafe {
            viMarkSymbol = if old != 0 { 0 } else { MARK_BOX };
            CmdMark()
        })
    }
}
pub fn day_text(day: u16) -> String {
    if day > 99 {
        return "?".into();
    }
    let mut b = [0u8; 2];
    unsafe { ByteTo2Digs(day as u8, b.as_mut_ptr()) };
    String::from_utf8_lossy(&b)
        .trim_start_matches('0')
        .to_string()
}
pub struct Locale {
    pub months: Vec<String>,
    pub weekdays: Vec<String>,
    pub day_abbrevs: Vec<String>,
}
impl Locale {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        fn series(text: &str, key: &str, n: usize) -> Result<Vec<String>, &'static str> {
            let mut out = vec![None; n];
            for l in text.lines() {
                if let Some(value) = l.trim().strip_prefix(key).and_then(|v| v.strip_prefix('+')) {
                    let Some((index, rest)) = value.split_once(',') else {
                        continue;
                    };
                    let Ok(i) = index.trim().parse::<usize>() else {
                        continue;
                    };
                    if i >= n {
                        return Err("resource index outside range");
                    }
                    let s = rest.trim();
                    let Some(s) = s
                        .strip_prefix('"')
                        .and_then(|s| s.split_once('"').map(|p| p.0))
                    else {
                        return Err("malformed resource string");
                    };
                    if s.is_empty() || s.len() > 64 || out[i].replace(s.to_string()).is_some() {
                        return Err("invalid duplicate resource string");
                    }
                }
            }
            out.into_iter()
                .map(|i| i.ok_or("missing locale resource string"))
                .collect()
        }
        if text.len() > 1024 * 1024 {
            return Err("resource too large");
        }
        Ok(Self {
            months: series(text, "IDS_MONTHS", 12)?,
            weekdays: series(text, "IDS_DAYSOFWEEK", 7)?,
            day_abbrevs: series(text, "IDS_DAYABBREVS", 7)?,
        })
    }
}
pub fn proof() {
    for n in 0..=0xab35 {
        let d = Date::from_number(n).unwrap();
        assert_eq!(d.day_number(), n);
    }
    let leap = Date::new(2024, 2, 29).unwrap();
    assert_eq!(leap.days_in_month(), 29);
    assert_eq!(leap.weekday(), 4);
    assert!(Date::new(2023, 2, 29).is_none());
    let jan = Date::new(2024, 1, 31).unwrap();
    let mut c = Calendar::new(jan, leap);
    let f = c.next_month(true, 420, 280);
    assert_eq!(f.selected, leap);
    assert_eq!(f.days.len(), 29);
    assert!(f.days[28].flags & TODAY_BIT != 0);
    assert_eq!(
        c.next_month(true, 420, 280).selected,
        Date::new(2024, 3, 31).unwrap()
    );
    c.select(leap, 420, 280);
    let m = c.mark(420, 280);
    assert_eq!(
        m.days[28].flags & (TODAY_BIT | MARK_MASK),
        TODAY_BIT | MARK_BOX
    );
    c.next_month(true, 420, 280);
    let m = c.next_month(false, 420, 280);
    assert!(m.days[28].flags & MARK_BOX != 0);
    let area = m.days[9].area;
    let click = c.click(
        (area.left + area.right) / 2,
        (area.top + area.bottom) / 2,
        true,
        420,
        280,
    );
    assert_eq!(click.selected.day(), 10);
    assert!(click.day_mode);
    c.select(leap, 420, 280);
    assert_eq!(c.mark(420, 280).days[28].flags & MARK_MASK, 0);
    let lo = Date::new(1980, 1, 1).unwrap();
    c.select(lo, 420, 280);
    assert_eq!(c.next_month(false, 420, 280).selected, lo);
    let hi = Date::new(2099, 12, 31).unwrap();
    c.select(hi, 420, 280);
    assert_eq!(c.next_month(true, 420, 280).selected, hi);
    assert_eq!(day_text(9), "9");
    assert_eq!(day_text(31), "31");
}
#[cfg(test)]
mod tests {
    #[test]
    fn original() {
        super::proof();
    }
}
