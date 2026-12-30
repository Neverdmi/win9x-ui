use crate::resource::{Entry, Menu};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
}
impl Rect {
    pub fn contains(self, x: i16, y: i16) -> bool {
        let (x, y) = (i32::from(x), i32::from(y));
        x >= i32::from(self.x)
            && y >= i32::from(self.y)
            && x < i32::from(self.x) + i32::from(self.w)
            && y < i32::from(self.y) + i32::from(self.h)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowView {
    pub area: Rect,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    pub submenu: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Redraw,
    Command(String),
    None,
}

pub const BAR_H: u16 = 26;
pub const ROW_H: u16 = 24;
pub const SEP_H: u16 = 8;

pub fn label(s: &str) -> String {
    let mut out = String::new();
    let mut c = s.chars().peekable();
    while let Some(ch) = c.next() {
        if ch == '&' {
            if c.peek() == Some(&'&') {
                c.next();
                out.push('&');
            }
        } else if ch == '\t' {
            out.push_str("    ");
        } else {
            out.push(ch);
        }
    }
    out
}
fn entry_label(e: &Entry) -> String {
    match e {
        Entry::Popup { label: s, .. } | Entry::Item { label: s, .. } => label(s),
        Entry::Separator => String::new(),
    }
}
fn entry_width(e: &Entry) -> u16 {
    let chars = entry_label(e).chars().count().min(120);
    (20 + chars as u16 * 8).max(50)
}

pub struct State {
    pub menu: Menu,
    path: Vec<usize>,
}
impl State {
    pub fn new(menu: Menu) -> Self {
        Self {
            menu,
            path: Vec::new(),
        }
    }
    pub fn is_open(&self) -> bool {
        !self.path.is_empty()
    }
    pub fn close(&mut self) {
        self.path.clear();
    }
    pub fn bars(&self) -> Vec<RowView> {
        let mut x = 0i16;
        self.menu
            .entries
            .iter()
            .map(|e| {
                let w = entry_width(e);
                let view = RowView {
                    area: Rect {
                        x,
                        y: 0,
                        w,
                        h: BAR_H,
                    },
                    label: entry_label(e),
                    enabled: true,
                    separator: false,
                    submenu: false,
                };
                x = x.saturating_add(w as i16);
                view
            })
            .collect()
    }
    /// Minimum client extent required to display every unscrolled menu path.
    pub fn minimum_extent(&self) -> (u16, u16) {
        fn visit(entries: &[Entry], x: u32, y: u32, extent: &mut (u32, u32)) {
            let width = u32::from(entries.iter().map(entry_width).max().unwrap_or(50).max(140));
            let mut yy = y;
            for entry in entries {
                if let Entry::Popup { entries: child, .. } = entry {
                    visit(child, x.saturating_add(width), yy, extent);
                }
                yy = yy.saturating_add(u32::from(if matches!(entry, Entry::Separator) {
                    SEP_H
                } else {
                    ROW_H
                }));
            }
            extent.0 = extent.0.max(x.saturating_add(width));
            extent.1 = extent.1.max(yy);
        }
        let mut extent = (0, u32::from(BAR_H));
        let mut x = 0u32;
        for entry in &self.menu.entries {
            if let Entry::Popup { entries, .. } = entry {
                visit(entries, x, u32::from(BAR_H), &mut extent);
            }
            x = x.saturating_add(u32::from(entry_width(entry)));
            extent.0 = extent.0.max(x);
        }
        (extent.0.min(4000) as u16, extent.1.min(4000) as u16)
    }
    fn entries_at(&self, path: &[usize]) -> Option<&[Entry]> {
        let mut entries = &self.menu.entries[..];
        for &i in path {
            match entries.get(i)? {
                Entry::Popup { entries: e, .. } => entries = e,
                _ => return None,
            }
        }
        Some(entries)
    }
    pub fn panels(&self) -> Vec<Vec<RowView>> {
        let bars = self.bars();
        let Some(&first) = self.path.first() else {
            return Vec::new();
        };
        let Some(bar) = bars.get(first) else {
            return Vec::new();
        };
        let mut x = bar.area.x;
        let mut y = BAR_H as i16;
        let mut out = Vec::new();
        for depth in 1..=self.path.len() {
            let Some(entries) = self.entries_at(&self.path[..depth]) else {
                break;
            };
            let width = entries.iter().map(entry_width).max().unwrap_or(50).max(140);
            let mut rows: Vec<RowView> = Vec::new();
            let mut yy = y;
            for e in entries {
                let h = if matches!(e, Entry::Separator) {
                    SEP_H
                } else {
                    ROW_H
                };
                let enabled = !matches!(e, Entry::Item { enabled: false, .. } | Entry::Separator);
                rows.push(RowView {
                    area: Rect {
                        x,
                        y: yy,
                        w: width,
                        h,
                    },
                    label: entry_label(e),
                    enabled,
                    separator: matches!(e, Entry::Separator),
                    submenu: matches!(e, Entry::Popup { .. }),
                });
                yy = yy.saturating_add(h as i16);
            }
            if let Some(&next) = self.path.get(depth) {
                if let Some(row) = rows.get(next) {
                    x = x.saturating_add(width as i16);
                    y = row.area.y;
                }
            }
            out.push(rows);
        }
        out
    }
    /// Pointer motion may switch an already-open menu, but never executes a command.
    pub fn hover(&mut self, x: i16, y: i16) -> bool {
        if !self.is_open() {
            return false;
        }
        if let Some(i) = self.bars().iter().position(|r| r.area.contains(x, y)) {
            if self.path.first() != Some(&i)
                && matches!(self.menu.entries.get(i), Some(Entry::Popup { .. }))
            {
                self.path = vec![i];
                return true;
            }
        }
        false
    }
    pub fn click(&mut self, x: i16, y: i16) -> Action {
        if let Some(i) = self.bars().iter().position(|r| r.area.contains(x, y)) {
            if self.path == [i] {
                self.close();
            } else if matches!(self.menu.entries.get(i), Some(Entry::Popup { .. })) {
                self.path = vec![i];
            }
            return Action::Redraw;
        }
        let panels = self.panels();
        for (d, rows) in panels.iter().enumerate().rev() {
            if let Some(i) = rows.iter().position(|r| r.area.contains(x, y)) {
                let path = &self.path[..d + 1];
                match self.entries_at(path).and_then(|e| e.get(i)) {
                    Some(Entry::Popup { .. }) => {
                        self.path.truncate(d + 1);
                        self.path.push(i);
                        return Action::Redraw;
                    }
                    Some(Entry::Item {
                        command,
                        enabled: true,
                        ..
                    }) => {
                        let c = command.clone();
                        self.close();
                        return Action::Command(c);
                    }
                    _ => return Action::None,
                }
            }
        }
        if self.is_open() {
            self.close();
            Action::Redraw
        } else {
            Action::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::parse_menu;
    #[test]
    fn shows_real_command() {
        let mut s=State::new(parse_menu("MAIN MENU\nBEGIN\nPOPUP \"&Test\"\nBEGIN\nMENUITEM \"&Open\", CMD_OPEN\nMENUITEM \"Disabled\", CMD_NO, INACTIVE\nEND\nEND\n","MAIN").unwrap());
        assert_eq!(s.click(3, 3), Action::Redraw);
        assert_eq!(s.click(3, 55), Action::None);
        assert_eq!(s.click(3, 30), Action::Command("CMD_OPEN".into()));
        assert!(!s.is_open());
    }
    #[test]
    fn mnemonic_literal() {
        assert_eq!(label("A&&B &C\tF1"), "A&B C    F1");
    }
}
