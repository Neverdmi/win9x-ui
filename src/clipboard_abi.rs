//! Native Rust scratch clipboard model. Never touches system selections.
use std::{collections::BTreeMap, sync::Mutex};

pub const AUTO: u16 = 0x400;
pub const CLEAR: u16 = 0x401;
pub const TEXT: u16 = 1;
pub const OEM: u16 = 7;
pub const CUSTOM: u16 = 0xc001;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatItem {
    pub id: u16,
    pub name: String,
    pub flags: u16,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub items: Vec<FormatItem>,
    pub enabled: BTreeMap<u16, bool>,
    pub checked: u16,
    pub format_count: usize,
    pub prompts: Vec<(String, String)>,
    pub invalidations: usize,
    pub selected: u16,
}
struct Data {
    formats: BTreeMap<u16, Vec<u8>>,
    strings: BTreeMap<u16, String>,
    items: Vec<FormatItem>,
    enabled: BTreeMap<u16, bool>,
    selected: u16,
    prompts: Vec<(String, String)>,
    invalidations: usize,
}
impl Data {
    fn label(&self, id: u16, fallback: &str) -> String {
        self.strings
            .get(&id)
            .cloned()
            .unwrap_or_else(|| fallback.to_owned())
    }
    fn refresh(&mut self) {
        let nonempty = !self.formats.is_empty();
        for id in [CLEAR, 0x403, 2] {
            self.enabled.insert(id, nonempty);
        }
        if !self.formats.contains_key(&self.selected) {
            self.selected = AUTO;
        }
        self.items = self
            .formats
            .keys()
            .map(|&id| {
                let readable = matches!(id, TEXT | OEM);
                FormatItem {
                    id,
                    name: self.label(
                        id,
                        if id == CUSTOM {
                            "Scratch binary"
                        } else {
                            "Unsupported data"
                        },
                    ),
                    flags: 0x100 | u16::from(!readable),
                }
            })
            .collect();
    }
    fn best(&self, id: u16) -> u16 {
        if id != AUTO && self.formats.contains_key(&id) {
            return id;
        }
        [TEXT, OEM]
            .into_iter()
            .find(|id| self.formats.contains_key(id))
            .or_else(|| self.formats.keys().copied().next())
            .unwrap_or(0)
    }
}
static DATA: Mutex<Option<Data>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Data) -> R) -> R {
    f(DATA
        .lock()
        .unwrap()
        .as_mut()
        .expect("scratch clipboard initialized"))
}
pub fn start(strings: BTreeMap<u16, String>) {
    let formats = BTreeMap::from([
        (
            TEXT,
            b"Scratch text only.\r\nOne\tTwo\r\nNo real clipboard data.\0".to_vec(),
        ),
        (OEM, b"Scratch OEM text.\r\nAlternate format.\0".to_vec()),
        (CUSTOM, vec![4, 3, 2, 0]),
    ]);
    let mut data = Data {
        formats,
        strings,
        items: vec![],
        enabled: BTreeMap::new(),
        selected: AUTO,
        prompts: vec![],
        invalidations: 0,
    };
    data.refresh();
    *DATA.lock().unwrap() = Some(data);
}
pub fn snapshot() -> Snapshot {
    with(|s| Snapshot {
        items: s.items.clone(),
        enabled: s.enabled.clone(),
        checked: s.selected,
        format_count: s.formats.len(),
        prompts: s.prompts.clone(),
        invalidations: s.invalidations,
        selected: s.selected,
    })
}
pub fn choose(id: u16) -> bool {
    with(|s| {
        if id != AUTO && !s.items.iter().any(|v| v.id == id && v.flags & 1 == 0) {
            return false;
        }
        s.selected = id;
        true
    })
}
pub fn best(id: u16) -> u16 {
    with(|s| s.best(id))
}
pub fn clear(yes: bool, fail: bool) -> bool {
    with(|s| {
        s.prompts.push((
            s.label(110, "Clear Clipboard"),
            s.label(111, "Clear clipboard contents?"),
        ));
        if !yes {
            return false;
        }
        if fail {
            s.prompts.push((
                s.label(102, "Clipboard error"),
                s.label(104, "Cannot delete clipboard contents."),
            ));
            return true;
        }
        s.formats.clear();
        s.refresh();
        s.invalidations += 1;
        true
    })
}

// Fixed-width rendering: expand tabs at column intervals, preserve empty
// logical lines and treat CR/LF as one separator. Wrap before exceeding the
// viewport to avoid writing a text run outside the original display pane.
fn text_lines(data: &[u8], columns: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = Vec::new();
    let mut iter = data.iter().copied().peekable();
    while let Some(b) = iter.next() {
        if b == 0 {
            break;
        }
        if b == b'\r' || b == b'\n' {
            if b == b'\r' && iter.peek() == Some(&b'\n') {
                iter.next();
            }
            out.push(String::from_utf8_lossy(&line).into_owned());
            line.clear();
        } else {
            let n = if b == b'\t' { 8 - line.len() % 8 } else { 1 };
            let ch = if b == b'\t' { b' ' } else { b };
            for _ in 0..n {
                if line.len() == columns {
                    out.push(String::from_utf8_lossy(&line).into_owned());
                    line.clear();
                }
                line.push(ch);
            }
        }
        if out.len() >= 100 {
            return out;
        }
    }
    if !line.is_empty() {
        out.push(String::from_utf8_lossy(&line).into_owned());
    }
    out
}
pub fn lines(width: u16) -> Vec<String> {
    with(|s| {
        let best = s.best(s.selected);
        if !matches!(best, TEXT | OEM) {
            return vec![];
        }
        s.formats
            .get(&best)
            .map(|data| text_lines(data, usize::from(width.max(12) / 6).min(200)))
            .unwrap_or_default()
    })
}
pub fn remove_fixture(id: u16) {
    with(|s| {
        s.formats.remove(&id);
        s.refresh();
        s.invalidations += 1;
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping_and_tabs() {
        assert_eq!(
            text_lines(b"One\tTwo\r\n\nabcdefghijkl\0", 8),
            ["One     ", "Two", "", "abcdefgh", "ijkl"]
        );
        assert_eq!(text_lines(b"abcdef\r\n\0", 6), ["abcdef"]);
    }
}
