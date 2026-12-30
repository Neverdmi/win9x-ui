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
    text: [[u8; COLS]; ROWS],
    attrs: [[u8; COLS]; ROWS],
    attr: u8,
    cursor: (usize, usize),
    saved: (usize, usize),
    tabs: [bool; COLS],
    parser: Parser,
}
impl Default for Screen {
    fn default() -> Self {
        Self {
            text: [[b' '; COLS]; ROWS],
            attrs: [[0; COLS]; ROWS],
            attr: 0,
            cursor: (0, 0),
            saved: (0, 0),
            tabs: std::array::from_fn(|i| i % 8 == 0),
            parser: Parser::Text,
        }
    }
}
impl Screen {
    fn erase(&mut self, r: usize, start: usize, end: usize) {
        self.text[r][start..end].fill(b' ');
        self.attrs[r][start..end].fill(0);
    }
    fn clear(&mut self) {
        for r in 0..ROWS {
            self.erase(r, 0, COLS);
        }
        self.cursor = (0, 0);
    }
    fn linefeed(&mut self) {
        if self.cursor.0 + 1 < ROWS {
            self.cursor.0 += 1;
        } else {
            self.text.rotate_left(1);
            self.attrs.rotate_left(1);
            self.erase(ROWS - 1, 0, COLS);
        }
    }
    fn print(&mut self, b: u8) {
        let (r, c) = self.cursor;
        self.text[r][c] = b;
        self.attrs[r][c] = self.attr;
        if c + 1 < COLS {
            self.cursor.1 += 1;
        } else {
            self.cursor.1 = 0;
            self.linefeed();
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
                    get(0, 1).saturating_sub(1).min(ROWS - 1),
                    get(1, 1).saturating_sub(1).min(COLS - 1),
                )
            }
            b'A' => self.cursor.0 = r.saturating_sub(get(0, 1)),
            b'B' => self.cursor.0 = r.saturating_add(get(0, 1)).min(ROWS - 1),
            b'C' => self.cursor.1 = c.saturating_add(get(0, 1)).min(COLS - 1),
            b'D' => self.cursor.1 = c.saturating_sub(get(0, 1)),
            b'J' => match get(0, 0) {
                0 => {
                    self.erase(r, c, COLS);
                    for row in r + 1..ROWS {
                        self.erase(row, 0, COLS);
                    }
                }
                1 => {
                    for row in 0..r {
                        self.erase(row, 0, COLS);
                    }
                    self.erase(r, 0, c + 1);
                }
                2 => self.clear(),
                _ => {}
            },
            b'K' => match get(0, 0) {
                0 => self.erase(r, c, COLS),
                1 => self.erase(r, 0, c + 1),
                2 => self.erase(r, 0, COLS),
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
                        self.cursor.1 = ((self.cursor.1 + 1)..COLS)
                            .find(|&i| self.tabs[i])
                            .unwrap_or(COLS - 1)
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
pub fn row(r: usize) -> Vec<u8> {
    SCREEN.with(|s| {
        s.borrow()
            .text
            .get(r)
            .map(|r| r.to_vec())
            .unwrap_or_default()
    })
}
pub fn attribute(r: usize, c: usize) -> u8 {
    SCREEN.with(|s| {
        s.borrow()
            .attrs
            .get(r)
            .and_then(|r| r.get(c))
            .copied()
            .unwrap_or(0)
    })
}
