//! Independent bounded UTF-8 terminal screen parser. PTY ownership stays in terminal_pty.
use std::cell::RefCell;
pub const COLS: usize = 80;
pub const ROWS: usize = 24;
#[derive(Default)]
enum Parser {
    #[default]
    Text,
    Escape,
    Csi(Vec<u8>),
    Discard,
    String,
    StringEscape,
    Intermediate,
}
struct Screen {
    text: Vec<Vec<char>>,
    attrs: Vec<Vec<u64>>,
    rows: usize,
    cols: usize,
    history: std::collections::VecDeque<(Vec<char>, Vec<u64>)>,
    view_back: usize,
    alt: Option<Box<Screen>>,
    history_cells: usize,
    margins: (usize, usize),
    cursor_visible: bool,
    application_cursor: bool,
    wrap_pending: bool,
    autowrap: bool,
    bracketed_paste: bool,
    responses: Vec<u8>,
    utf8: [u8; 4],
    utf8_len: usize,
    utf8_need: usize,
    attr: u64,
    cursor: (usize, usize),
    saved: (usize, usize),
    tabs: Vec<bool>,
    parser: Parser,
}
impl Default for Screen {
    fn default() -> Self {
        Self {
            text: vec![vec![' '; COLS]; ROWS],
            attrs: vec![vec![0; COLS]; ROWS],
            rows: ROWS,
            cols: COLS,
            history: std::collections::VecDeque::new(),
            view_back: 0,
            alt: None,
            history_cells: 0,
            margins: (0, ROWS - 1),
            cursor_visible: true,
            application_cursor: false,
            wrap_pending: false,
            autowrap: true,
            bracketed_paste: false,
            responses: Vec::new(),
            utf8: [0; 4],
            utf8_len: 0,
            utf8_need: 0,
            attr: 0,
            cursor: (0, 0),
            saved: (0, 0),
            tabs: (0..COLS).map(|i| i % 8 == 0).collect(),
            parser: Parser::Text,
        }
    }
}
impl Screen {
    fn push_history(&mut self, mut row: Vec<char>, mut attrs: Vec<u64>) {
        if self.alt.is_some() {
            return;
        }
        // Trim only default blank cells, not colored background or text.
        let used = row
            .iter()
            .zip(&attrs)
            .rposition(|(&ch, &style)| ch != ' ' || style != 0)
            .map_or(0, |i| i + 1);
        row.truncate(used);
        attrs.truncate(used);
        row.shrink_to_fit();
        attrs.shrink_to_fit();
        while self.history.len() >= 2000 || self.history_cells + row.len() > 131072 {
            if let Some((old, _)) = self.history.pop_front() {
                self.history_cells -= old.len();
            } else {
                break;
            }
        }
        self.history_cells += row.len();
        self.history.push_back((row, attrs));
        if self.view_back != 0 {
            self.view_back = (self.view_back + 1).min(self.history.len());
        }
    }
    fn resize(&mut self, rows: usize, cols: usize) {
        let rows = rows.clamp(1, 250);
        let cols = cols.clamp(1, 700);
        if rows == self.rows && cols == self.cols {
            return;
        }
        // Preserve the cursor and as many visible rows as possible. Rows
        // removed above the cursor remain available in bounded scrollback.
        if rows < self.rows {
            let remove = self.cursor.0.saturating_sub(rows - 1).min(self.rows - rows);
            for _ in 0..remove {
                let line = self.text.remove(0);
                let attr = self.attrs.remove(0);
                self.push_history(line, attr);
            }
            self.cursor.0 = self.cursor.0.saturating_sub(remove);
            self.saved.0 = self.saved.0.saturating_sub(remove);
            self.text.truncate(rows);
            self.attrs.truncate(rows);
        } else if rows > self.rows {
            // Restore previous top-of-screen rows when available; otherwise
            // expanding exposes blank rows below existing ones.
            let restore = (rows - self.rows).min(self.history.len());
            for _ in 0..restore {
                let (line, a) = self.history.pop_back().unwrap();
                self.history_cells -= line.len();
                self.text.insert(0, line);
                self.attrs.insert(0, a);
            }
            self.cursor.0 += restore;
            self.saved.0 += restore;
            self.text.resize_with(rows, || vec![' '; cols]);
            self.attrs.resize_with(rows, || vec![0; cols]);
        }
        // Retain hidden columns on horizontal shrink; expanding restores
        // the original cells unless the active terminal cleared them.
        for line in &mut self.text {
            if line.len() < cols {
                line.resize(cols, ' ');
            }
        }
        for line in &mut self.attrs {
            if line.len() < cols {
                line.resize(cols, 0);
            }
        }
        if self.tabs.len() < cols {
            self.tabs
                .extend((self.tabs.len()..cols).map(|i| i % 8 == 0));
        }
        self.rows = rows;
        self.cols = cols;
        self.cursor.0 = self.cursor.0.min(rows - 1);
        self.cursor.1 = self.cursor.1.min(cols - 1);
        self.saved.0 = self.saved.0.min(rows - 1);
        self.saved.1 = self.saved.1.min(cols - 1);
        self.margins = (0, rows - 1);
        self.wrap_pending = false;
        if let Some(saved) = &mut self.alt {
            saved.resize(rows, cols);
        }
        self.view_back = self.view_back.min(self.history.len());
    }
    fn erase(&mut self, r: usize, start: usize, end: usize) {
        // Erasing to the right margin also clears any hidden columns.
        let end = if end == self.cols {
            self.text[r].len()
        } else {
            end
        };
        self.text[r][start..end].fill(' ');
        self.attrs[r][start..end].fill(self.attr & BG_MASK);
    }
    fn clear(&mut self) {
        for r in 0..self.rows {
            self.erase(r, 0, self.cols);
        }
        self.cursor = (0, 0);
        self.view_back = 0;
        self.wrap_pending = false;
    }
    fn scroll_region(&mut self, up: bool, count: usize) {
        let (top, bottom) = self.margins;
        for _ in 0..count.min(bottom - top + 1) {
            if up {
                let t = self.text.remove(top);
                let a = self.attrs.remove(top);
                if top == 0 && bottom == self.rows - 1 {
                    self.push_history(t, a);
                }
                self.text.insert(bottom, vec![' '; self.cols]);
                self.attrs
                    .insert(bottom, vec![self.attr & BG_MASK; self.cols]);
            } else {
                self.text.remove(bottom);
                self.attrs.remove(bottom);
                self.text.insert(top, vec![' '; self.cols]);
                self.attrs.insert(top, vec![self.attr & BG_MASK; self.cols]);
            }
        }
    }
    fn linefeed(&mut self) {
        self.wrap_pending = false;
        if self.cursor.0 == self.margins.1 {
            self.scroll_region(true, 1);
        } else {
            self.cursor.0 = (self.cursor.0 + 1).min(self.rows - 1);
        }
    }
    fn print(&mut self, b: char) {
        if self.wrap_pending && self.autowrap {
            self.cursor.1 = 0;
            self.linefeed();
        }
        let (r, c) = self.cursor;
        self.text[r][c] = b;
        self.attrs[r][c] = self.attr;
        if c + 1 < self.cols {
            self.cursor.1 += 1;
            self.wrap_pending = false;
        } else {
            self.wrap_pending = self.autowrap;
        }
    }
    fn alternate(&mut self, set: bool) {
        if set && self.alt.is_none() {
            let mut next = Screen::default();
            next.resize(self.rows, self.cols);
            next.application_cursor = self.application_cursor;
            next.bracketed_paste = self.bracketed_paste;
            next.alt = Some(Box::new(std::mem::take(self)));
            *self = next;
        } else if !set {
            if let Some(mut original) = self.alt.take() {
                original.application_cursor = self.application_cursor;
                original.bracketed_paste = self.bracketed_paste;
                *self = *original;
            }
        }
    }
    fn set_color(&mut self, fg: bool, rgb: u32) {
        let (shift, mask) = if fg { (8, FG_MASK) } else { (33, BG_MASK) };
        self.attr = (self.attr & !mask) | ((u64::from(rgb) + 1) << shift);
    }
    fn visible(&self, r: usize) -> Option<(&[char], &[u64])> {
        if r >= self.rows {
            return None;
        }
        let i = self.history.len().saturating_sub(self.view_back) + r;
        if i < self.history.len() {
            self.history.get(i).map(|(t, a)| (&t[..], &a[..]))
        } else {
            let i = i - self.history.len();
            self.text
                .get(i)
                .zip(self.attrs.get(i))
                .map(|(t, a)| (&t[..], &a[..]))
        }
    }
    fn csi(&mut self, seq: &[u8], final_byte: u8) {
        let private = seq.first() == Some(&b'?');
        let seq = if private { &seq[1..] } else { seq };
        if seq.iter().any(|b| !b.is_ascii_digit() && *b != b';') {
            return;
        }
        let args: Vec<usize> = seq
            .split(|b| *b == b';')
            .map(|n| {
                n.iter().fold(0usize, |a, b| {
                    a.saturating_mul(10).saturating_add(usize::from(*b - b'0'))
                })
            })
            .collect();
        let get =
            |i: usize, default: usize| args.get(i).copied().filter(|&v| v > 0).unwrap_or(default);
        if private {
            if matches!(final_byte, b'h' | b'l') {
                let set = final_byte == b'h';
                for mode in args {
                    match mode {
                        1 => self.application_cursor = set,
                        7 => self.autowrap = set,
                        25 => self.cursor_visible = set,
                        47 | 1047 | 1049 => self.alternate(set),
                        2004 => self.bracketed_paste = set,
                        _ => {}
                    }
                }
            }
            return;
        }
        if final_byte != b'm' {
            self.wrap_pending = false;
        }
        let (r, c) = self.cursor;
        match final_byte {
            b'H' | b'f' => {
                self.cursor = (
                    get(0, 1).saturating_sub(1).min(self.rows - 1),
                    get(1, 1).saturating_sub(1).min(self.cols - 1),
                )
            }
            b'A' => self.cursor.0 = r.saturating_sub(get(0, 1)),
            b'B' => self.cursor.0 = r.saturating_add(get(0, 1)).min(self.rows - 1),
            b'C' => self.cursor.1 = c.saturating_add(get(0, 1)).min(self.cols - 1),
            b'D' => self.cursor.1 = c.saturating_sub(get(0, 1)),
            b'G' => self.cursor.1 = get(0, 1).saturating_sub(1).min(self.cols - 1),
            b'd' => self.cursor.0 = get(0, 1).saturating_sub(1).min(self.rows - 1),
            b'E' => self.cursor = (r.saturating_add(get(0, 1)).min(self.rows - 1), 0),
            b'F' => self.cursor = (r.saturating_sub(get(0, 1)), 0),
            b's' => self.saved = self.cursor,
            b'u' => self.cursor = self.saved,
            b'r' => {
                let top = get(0, 1).saturating_sub(1);
                let bottom = get(1, self.rows).saturating_sub(1).min(self.rows - 1);
                if top < bottom {
                    self.margins = (top, bottom);
                    self.cursor = (0, 0);
                }
            }
            b'S' => self.scroll_region(true, get(0, 1)),
            b'T' => self.scroll_region(false, get(0, 1)),
            b'L' | b'M' => {
                let (top, bottom) = self.margins;
                if r >= top && r <= bottom {
                    self.margins.0 = r;
                    self.scroll_region(final_byte == b'M', get(0, 1));
                    self.margins.0 = top;
                }
            }
            b'@' | b'P' => {
                let n = get(0, 1).min(self.cols - c);
                if final_byte == b'@' {
                    self.text[r].copy_within(c..self.cols - n, c + n);
                    self.attrs[r].copy_within(c..self.cols - n, c + n);
                    self.erase(r, c, c + n);
                } else {
                    self.text[r].copy_within(c + n..self.cols, c);
                    self.attrs[r].copy_within(c + n..self.cols, c);
                    self.erase(r, self.cols - n, self.cols);
                }
            }
            b'X' => self.erase(r, c, c.saturating_add(get(0, 1)).min(self.cols)),
            b'n' if get(0, 0) == 6 => {
                if self.responses.len() < 1024 {
                    self.responses
                        .extend(format!("\x1b[{};{}R", r + 1, c + 1).bytes());
                }
            }
            b'n' if get(0, 0) == 5 => {
                if self.responses.len() < 1024 {
                    self.responses.extend(b"\x1b[0n");
                }
            }
            b'c' => {
                if self.responses.len() < 1024 {
                    self.responses.extend(b"\x1b[?1;2c");
                }
            }
            b'J' => match get(0, 0) {
                0 => {
                    self.erase(r, c, self.cols);
                    for row in r + 1..self.rows {
                        self.erase(row, 0, self.cols);
                    }
                }
                1 => {
                    for row in 0..r {
                        self.erase(row, 0, self.cols);
                    }
                    self.erase(r, 0, c + 1);
                }
                2 => {
                    for row in 0..self.rows {
                        self.erase(row, 0, self.cols);
                    }
                }
                3 => {
                    self.history.clear();
                    self.history_cells = 0;
                    self.view_back = 0;
                }
                _ => {}
            },
            b'K' => match get(0, 0) {
                0 => self.erase(r, c, self.cols),
                1 => self.erase(r, 0, c + 1),
                2 => self.erase(r, 0, self.cols),
                _ => {}
            },
            b'm' => {
                let mut i = 0;
                while i < args.len() {
                    let a = args[i];
                    match a {
                        0 => self.attr = 0,
                        1 => self.attr |= 1,
                        4 => self.attr |= 8,
                        7 => self.attr |= 2,
                        22 => self.attr &= !1,
                        24 => self.attr &= !8,
                        27 => self.attr &= !2,
                        30..=37 => self.set_color(true, palette(a - 30)),
                        40..=47 => self.set_color(false, palette(a - 40)),
                        90..=97 => self.set_color(true, palette(a - 90 + 8)),
                        100..=107 => self.set_color(false, palette(a - 100 + 8)),
                        39 => self.attr &= !FG_MASK,
                        49 => self.attr &= !BG_MASK,
                        38 | 48 => {
                            if args.get(i + 1) == Some(&5) {
                                if let Some(&n) = args.get(i + 2) {
                                    if n < 256 {
                                        self.set_color(a == 38, palette(n));
                                    }
                                }
                                i += 2;
                            } else if args.get(i + 1) == Some(&2) {
                                if let Some(rgb) = args.get(i + 2..i + 5) {
                                    if rgb.iter().all(|&v| v < 256) {
                                        self.set_color(
                                            a == 38,
                                            ((rgb[0] << 16) | (rgb[1] << 8) | rgb[2]) as u32,
                                        );
                                    }
                                }
                                i += 4;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            b'g' => match get(0, 0) {
                0 => self.tabs[c] = false,
                3 => self.tabs.fill(false),
                _ => {}
            },
            _ => {}
        }
    }
    fn feed(&mut self, b: u8) {
        if matches!(self.parser, Parser::String | Parser::StringEscape) {
            self.parser = if b == 7 || (matches!(self.parser, Parser::StringEscape) && b == b'\\') {
                Parser::Text
            } else if b == 27 {
                Parser::StringEscape
            } else {
                Parser::String
            };
            return;
        }
        if matches!(self.parser, Parser::Text) && self.utf8_need > 0 {
            if b & 0xc0 == 0x80 {
                self.utf8[self.utf8_len] = b;
                self.utf8_len += 1;
                if self.utf8_len == self.utf8_need {
                    let ch = std::str::from_utf8(&self.utf8[..self.utf8_len])
                        .ok()
                        .and_then(|s| s.chars().next())
                        .unwrap_or('\u{fffd}');
                    self.utf8_need = 0;
                    self.print(ch);
                }
                return;
            }
            self.utf8_need = 0;
            self.print('\u{fffd}');
        }
        if b == 27 {
            self.parser = Parser::Escape;
            return;
        }
        let prev = std::mem::take(&mut self.parser);
        self.parser = match prev {
            Parser::Text => {
                match b {
                    13 => {
                        self.cursor.1 = 0;
                        self.wrap_pending = false;
                    }
                    10 => self.linefeed(),
                    8 => {
                        self.cursor.1 = self.cursor.1.saturating_sub(1);
                        self.wrap_pending = false;
                    }
                    9 => {
                        self.cursor.1 = ((self.cursor.1 + 1)..self.cols)
                            .find(|&i| self.tabs[i])
                            .unwrap_or(self.cols - 1)
                    }
                    12 => self.clear(),
                    32..=126 => self.print(char::from(b)),
                    0xc2..=0xf4 => {
                        self.utf8[0] = b;
                        self.utf8_len = 1;
                        self.utf8_need = if b < 0xe0 {
                            2
                        } else if b < 0xf0 {
                            3
                        } else {
                            4
                        };
                    }
                    0x80..=0xff => self.print('\u{fffd}'),
                    _ => {}
                }
                Parser::Text
            }
            Parser::Escape => match b {
                b'[' => Parser::Csi(Vec::new()),
                b']' | b'P' | b'^' | b'_' | b'X' => Parser::String,
                0x20..=0x2f => Parser::Intermediate,
                b'D' => {
                    self.linefeed();
                    Parser::Text
                }
                b'E' => {
                    self.cursor.1 = 0;
                    self.linefeed();
                    Parser::Text
                }
                b'M' => {
                    if self.cursor.0 == self.margins.0 {
                        self.scroll_region(false, 1)
                    } else {
                        self.cursor.0 = self.cursor.0.saturating_sub(1)
                    };
                    Parser::Text
                }
                b'7' => {
                    self.saved = self.cursor;
                    Parser::Text
                }
                b'8' => {
                    self.cursor = self.saved;
                    Parser::Text
                }
                b'H' => {
                    self.tabs[self.cursor.1] = true;
                    Parser::Text
                }
                _ => Parser::Text,
            },
            Parser::Csi(mut seq) => {
                if (0x40..=0x7e).contains(&b) {
                    self.csi(&seq, b);
                    Parser::Text
                } else if seq.len() < 96
                    && (b.is_ascii_digit() || b == b';' || (b == b'?' && seq.is_empty()))
                {
                    seq.push(b);
                    Parser::Csi(seq)
                } else {
                    Parser::Discard
                }
            }
            Parser::String | Parser::StringEscape => Parser::Text,
            Parser::Intermediate => {
                if (0x30..=0x7e).contains(&b) {
                    Parser::Text
                } else {
                    Parser::Intermediate
                }
            }
            Parser::Discard => {
                if (0x40..=0x7e).contains(&b) {
                    Parser::Text
                } else {
                    Parser::Discard
                }
            }
        };
    }
}
thread_local! {static SCREEN:RefCell<Screen>=RefCell::new(Screen::default());}
pub fn reset() {
    SCREEN.with(|s| *s.borrow_mut() = Screen::default());
}
pub fn clear() {
    SCREEN.with(|s| s.borrow_mut().clear());
}
pub fn feed(data: &[u8]) {
    SCREEN.with(|s| {
        let mut s = s.borrow_mut();
        for &b in data {
            s.feed(b);
        }
    });
}
pub fn cursor() -> (usize, usize) {
    SCREEN.with(|s| s.borrow().cursor)
}
pub fn dimensions() -> (usize, usize) {
    SCREEN.with(|s| {
        let s = s.borrow();
        (s.rows, s.cols)
    })
}
pub fn resize(rows: usize, cols: usize) {
    SCREEN.with(|s| s.borrow_mut().resize(rows, cols));
}
pub fn scroll(delta: isize) {
    SCREEN.with(|s| {
        let mut s = s.borrow_mut();
        s.view_back = s
            .view_back
            .saturating_add_signed(delta)
            .min(s.history.len());
    });
}
pub fn follow() {
    SCREEN.with(|s| s.borrow_mut().view_back = 0);
}
pub fn at_bottom() -> bool {
    SCREEN.with(|s| s.borrow().view_back == 0)
}
pub fn characters(r: usize) -> Vec<char> {
    SCREEN.with(|s| {
        let s = s.borrow();
        let mut line = s
            .visible(r)
            .map(|(t, _)| t[..t.len().min(s.cols)].to_vec())
            .unwrap_or_default();
        line.resize(s.cols, ' ');
        line
    })
}
pub fn row(r: usize) -> Vec<u8> {
    characters(r).iter().collect::<String>().into_bytes()
}
pub fn attribute(r: usize, c: usize) -> u64 {
    SCREEN.with(|s| {
        s.borrow()
            .visible(r)
            .and_then(|(_, a)| a.get(c))
            .copied()
            .unwrap_or(0)
    })
}

pub fn styles(r: usize) -> Vec<u64> {
    SCREEN.with(|s| {
        let s = s.borrow();
        let mut a = s
            .visible(r)
            .map(|(_, a)| a[..a.len().min(s.cols)].to_vec())
            .unwrap_or_default();
        a.resize(s.cols, 0);
        a
    })
}
pub fn cursor_visible() -> bool {
    SCREEN.with(|s| s.borrow().cursor_visible)
}
pub fn application_cursor() -> bool {
    SCREEN.with(|s| s.borrow().application_cursor)
}
pub fn bracketed_paste() -> bool {
    SCREEN.with(|s| s.borrow().bracketed_paste)
}
pub fn responses() -> Vec<u8> {
    SCREEN.with(|s| std::mem::take(&mut s.borrow_mut().responses))
}
pub const FG_MASK: u64 = 0x1ffffff << 8;
pub const BG_MASK: u64 = 0x1ffffff << 33;
pub const DEFAULT_FG: u32 = 0x000000;
pub const DEFAULT_BG: u32 = 0xffffff;
pub fn colors(style: u64) -> (u32, u32) {
    let fg = ((style & FG_MASK) >> 8) as u32;
    let bg = ((style & BG_MASK) >> 33) as u32;
    let fg = fg.checked_sub(1).unwrap_or(DEFAULT_FG);
    let bg = bg.checked_sub(1).unwrap_or(DEFAULT_BG);
    if style & 2 != 0 {
        (bg, fg)
    } else {
        (fg, bg)
    }
}
fn palette(n: usize) -> u32 {
    const P: [u32; 16] = [
        // Theme-defined 16 ANSI colors, with dark hues legible on white.
        // Indexed cube (16..231) and ramp (232..255) stay standard.
        0x000000, 0xa40000, 0x126020, 0x705000, 0x1645aa, 0x902080, 0x00666b, 0x444444, 0x606060,
        0xc32828, 0x007d34, 0x805600, 0x005fc4, 0xa21d8c, 0x007c86, 0xffffff,
    ];
    if n < 16 {
        P[n]
    } else if n < 232 {
        let i = n - 16;
        let level = |k: usize| if k == 0 { 0 } else { 55 + 40 * k };
        ((level(i / 36) << 16) | (level((i / 6) % 6) << 8) | level(i % 6)) as u32
    } else {
        ((8 + 10 * (n - 232)) as u32) * 0x10101
    }
}
