//! Independent bounded ASCII terminal screen parser. PTY ownership stays in terminal_pty.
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
}
struct Screen {
    text: Vec<Vec<u8>>,
    attrs: Vec<Vec<u8>>,
    rows: usize,
    cols: usize,
    history: std::collections::VecDeque<(Vec<u8>, Vec<u8>)>,
    view_back: usize,
    attr: u8,
    cursor: (usize, usize),
    saved: (usize, usize),
    tabs: Vec<bool>,
    parser: Parser,
}
impl Default for Screen {
    fn default() -> Self {
        Self {
            text: vec![vec![b' '; COLS]; ROWS],
            attrs: vec![vec![0; COLS]; ROWS],
            rows: ROWS,
            cols: COLS,
            history: std::collections::VecDeque::new(),
            view_back: 0,
            attr: 0,
            cursor: (0, 0),
            saved: (0, 0),
            tabs: (0..COLS).map(|i| i % 8 == 0).collect(),
            parser: Parser::Text,
        }
    }
}
impl Screen {
    fn push_history(&mut self, row: Vec<u8>, attrs: Vec<u8>) {
        if self.history.len() == 2000 {
            self.history.pop_front();
        }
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
                self.text.insert(0, line);
                self.attrs.insert(0, a);
            }
            self.cursor.0 += restore;
            self.saved.0 += restore;
            self.text.resize_with(rows, || vec![b' '; cols]);
            self.attrs.resize_with(rows, || vec![0; cols]);
        }
        // Retain hidden columns on horizontal shrink; expanding restores
        // the original cells unless the active terminal cleared them.
        for line in &mut self.text {
            if line.len() < cols {
                line.resize(cols, b' ');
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
        self.view_back = self.view_back.min(self.history.len());
    }
    fn erase(&mut self, r: usize, start: usize, end: usize) {
        // Erasing to the right margin also clears any hidden columns.
        let end = if end == self.cols {
            self.text[r].len()
        } else {
            end
        };
        self.text[r][start..end].fill(b' ');
        self.attrs[r][start..end].fill(0);
    }
    fn clear(&mut self) {
        for r in 0..self.rows {
            self.erase(r, 0, self.cols);
        }
        self.cursor = (0, 0);
        self.view_back = 0;
    }
    fn linefeed(&mut self) {
        if self.cursor.0 + 1 < self.rows {
            self.cursor.0 += 1;
        } else {
            let line = self.text.remove(0);
            let attr = self.attrs.remove(0);
            self.push_history(line, attr);
            self.text.push(vec![b' '; self.cols]);
            self.attrs.push(vec![0; self.cols]);
        }
    }
    fn print(&mut self, b: u8) {
        let (r, c) = self.cursor;
        self.text[r][c] = b;
        self.attrs[r][c] = self.attr;
        if c + 1 < self.cols {
            self.cursor.1 += 1;
        } else {
            self.cursor.1 = 0;
            self.linefeed();
        }
    }
    fn visible(&self, r: usize) -> Option<(&[u8], &[u8])> {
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
                2 => self.clear(),
                _ => {}
            },
            b'K' => match get(0, 0) {
                0 => self.erase(r, c, self.cols),
                1 => self.erase(r, 0, c + 1),
                2 => self.erase(r, 0, self.cols),
                _ => {}
            },
            b'm' => {
                for a in args {
                    match a {
                        0 => self.attr = 0,
                        1 => self.attr |= 1,
                        4 => self.attr |= 8,
                        5 => self.attr |= 4,
                        7 => self.attr |= 2,
                        22 => self.attr &= !1,
                        24 => self.attr &= !8,
                        25 => self.attr &= !4,
                        27 => self.attr &= !2,
                        _ => {}
                    }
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
        if b == 27 {
            self.parser = Parser::Escape;
            return;
        }
        let prev = std::mem::take(&mut self.parser);
        self.parser = match prev {
            Parser::Text => {
                match b {
                    13 => self.cursor.1 = 0,
                    10 => self.linefeed(),
                    8 => self.cursor.1 = self.cursor.1.saturating_sub(1),
                    9 => {
                        self.cursor.1 = ((self.cursor.1 + 1)..self.cols)
                            .find(|&i| self.tabs[i])
                            .unwrap_or(self.cols - 1)
                    }
                    12 => self.clear(),
                    32..=126 => self.print(b),
                    _ => {}
                }
                Parser::Text
            }
            Parser::Escape => match b {
                b'[' => Parser::Csi(Vec::new()),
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
                    if seq.split(|b| *b == b';').all(|n| n.len() <= 3) {
                        self.csi(&seq, b);
                    }
                    Parser::Text
                } else if seq.len() < 40
                    && (b.is_ascii_digit() || b == b';')
                    && seq.iter().filter(|&&b| b == b';').count() < 9
                {
                    seq.push(b);
                    Parser::Csi(seq)
                } else {
                    Parser::Discard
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
pub fn row(r: usize) -> Vec<u8> {
    SCREEN.with(|s| {
        let s = s.borrow();
        let mut line = s
            .visible(r)
            .map(|(t, _)| t[..t.len().min(s.cols)].to_vec())
            .unwrap_or_default();
        line.resize(s.cols, b' ');
        line
    })
}
pub fn attribute(r: usize, c: usize) -> u8 {
    SCREEN.with(|s| {
        s.borrow()
            .visible(r)
            .and_then(|(_, a)| a.get(c))
            .copied()
            .unwrap_or(0)
    })
}
