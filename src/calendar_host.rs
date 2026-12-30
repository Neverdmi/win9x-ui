//! Native Rust state and Gregorian date calculations for Calendar.
use std::collections::BTreeMap;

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
        let d = Self {
            month: month - 1,
            day: day - 1,
            year: year - 1980,
        };
        if day > d.days_in_month() {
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
        let days_years: u32 = (1980..self.year())
            .map(|y| if leap_year(y) { 366 } else { 365 })
            .sum();
        let days_months: u32 = (1..self.month())
            .map(|m| u32::from(days_month(self.year(), m)))
            .sum();
        (days_years + days_months + u32::from(self.day)) as u16
    }
    pub fn from_number(d: u16) -> Option<Self> {
        if d > 0xab35 {
            return None;
        }
        let mut days = u32::from(d);
        let mut year = 1980;
        loop {
            let span = if leap_year(year) { 366 } else { 365 };
            if days < span {
                break;
            }
            days -= span;
            year += 1;
        }
        let mut month = 1;
        while days >= u32::from(days_month(year, month)) {
            days -= u32::from(days_month(year, month));
            month += 1;
        }
        Self::new(year, month, days as u16 + 1)
    }
    pub fn days_in_month(self) -> u16 {
        days_month(self.year(), self.month())
    }
    pub fn weekday(self) -> u16 {
        (self.day_number() + 2) % 7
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
fn leap_year(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}
fn days_month(year: u16, month: u16) -> u16 {
    match month {
        2 if leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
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
    pub fn snapshot(&mut self, w: i32, h: i32) -> Snapshot {
        assert!((140..=4096).contains(&w) && (120..=4096).contains(&h));
        let first = Date::new(self.selected.year(), self.selected.month(), 1).unwrap();
        let start = usize::from(first.weekday());
        let days = usize::from(first.days_in_month());
        let weeks = (start + days).div_ceil(7);
        let columns = std::array::from_fn(|i| w * i as i32 / 7);
        let rows = std::array::from_fn(|i| h * (i.min(weeks) as i32) / weeks as i32);
        let entries = (0..days)
            .map(|d| {
                let index = start + d;
                let row = index / 7;
                let col = index % 7;
                let n = first.day_number() + d as u16;
                let flags = self.marks.get(&n).copied().unwrap_or(0)
                    | if n == self.today().day_number() {
                        TODAY_BIT
                    } else {
                        0
                    };
                Cell {
                    day: d as u16 + 1,
                    flags,
                    area: Rect {
                        left: columns[col],
                        top: rows[row],
                        right: columns[col + 1],
                        bottom: rows[row + 1],
                    },
                }
            })
            .collect();
        Snapshot {
            selected: self.selected,
            weeks: weeks as i32,
            days: entries,
            columns,
            rows,
            day_mode: self.day_mode,
        }
    }
    pub fn next_month(&mut self, next: bool, w: i32, h: i32) -> Snapshot {
        let now = i32::from(self.selected.year) * 12 + i32::from(self.selected.month);
        let target = now + if next { 1 } else { -1 };
        if (0..120 * 12).contains(&target) {
            let year = 1980 + (target / 12) as u16;
            let month = (target % 12) as u16 + 1;
            self.selected =
                Date::new(year, month, (self.sticky + 1).min(days_month(year, month))).unwrap();
        }
        self.snapshot(w, h)
    }
    pub fn select(&mut self, d: Date, w: i32, h: i32) -> Snapshot {
        self.selected = d;
        self.sticky = d.day;
        self.snapshot(w, h)
    }
    pub fn click(&mut self, x: i32, y: i32, double: bool, w: i32, h: i32) -> Snapshot {
        let view = self.snapshot(w, h);
        if let Some(cell) = view
            .days
            .iter()
            .find(|c| x >= c.area.left && x < c.area.right && y >= c.area.top && y < c.area.bottom)
        {
            self.selected =
                Date::new(self.selected.year(), self.selected.month(), cell.day).unwrap();
            self.sticky = self.selected.day;
            if double {
                self.day_mode = true;
            }
        }
        self.snapshot(w, h)
    }
    pub fn mark(&mut self, w: i32, h: i32) -> Snapshot {
        let key = self.selected.day_number();
        if self.marks.remove(&key).is_none() {
            self.marks.insert(key, MARK_BOX);
        }
        self.snapshot(w, h)
    }
}
pub fn day_text(day: u16) -> String {
    if day > 99 {
        "?".into()
    } else {
        day.to_string()
    }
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
