//! Native Rust Cardfile model, sorted records and cyclic text search.
use std::{collections::BTreeMap, path::Path};
#[derive(Clone)]
struct Header {
    id: u32,
    line: [u8; 41],
}
impl Header {
    fn text(&self) -> String {
        self.line
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| char::from(*b))
            .collect()
    }
}
fn latin(s: &str) -> Option<Vec<u8>> {
    s.chars()
        .map(|c| {
            if c != '\0' && c as u32 <= 255 {
                Some(c as u8)
            } else {
                None
            }
        })
        .collect()
}
fn text(b: &[u8]) -> String {
    b.iter().map(|b| char::from(*b)).collect()
}
fn body_limit(s: &str) -> Option<Vec<u8>> {
    let b = latin(s)?;
    if b.len() <= 450
        && b.iter()
            .all(|v| *v >= 32 || matches!(*v, b'\r' | b'\n' | b'\t'))
    {
        Some(b)
    } else {
        None
    }
}
fn title_limit(s: &str) -> Option<Vec<u8>> {
    let b = latin(s)?;
    if !b.is_empty() && b.len() <= 40 && b.iter().all(|v| *v >= 32) {
        Some(b)
    } else {
        None
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u32,
    pub title: String,
    pub body: String,
}
pub struct Cardfile {
    next: u32,
    heads: Vec<Header>,
    bodies: BTreeMap<u32, String>,
    selected: usize,
    selection: (u16, u16),
    last_search: String,
}
impl Default for Cardfile {
    fn default() -> Self {
        Self {
            next: 1,
            heads: vec![],
            bodies: BTreeMap::new(),
            selected: 0,
            selection: (0, 0),
            last_search: String::new(),
        }
    }
}
impl Cardfile {
    pub fn entries(&self) -> Vec<Entry> {
        self.heads
            .iter()
            .map(|h| Entry {
                id: h.id,
                title: h.text(),
                body: self.bodies.get(&h.id).cloned().unwrap_or_default(),
            })
            .collect()
    }
    pub fn selected_index(&self) -> usize {
        self.selected
    }
    pub fn selection(&self) -> (u16, u16) {
        self.selection
    }
    pub fn current(&self) -> Option<Entry> {
        self.heads.get(self.selected).map(|h| Entry {
            id: h.id,
            title: h.text(),
            body: self.bodies.get(&h.id).cloned().unwrap_or_default(),
        })
    }
    pub fn select(&mut self, i: usize) -> bool {
        if i >= self.heads.len() {
            return false;
        }
        self.selected = i;
        self.selection = (0, 0);
        true
    }
    pub fn add(&mut self, title: &str, body: &str) -> Result<usize, &'static str> {
        if self.heads.len() >= 512 {
            return Err("card count limit");
        }
        let raw = title_limit(title).ok_or("invalid card title")?;
        body_limit(body).ok_or("invalid card body")?;
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or("card id limit")?;
        self.bodies.insert(id, body.into());
        let mut line = [0u8; 41];
        line[..raw.len()].copy_from_slice(&raw);
        let header = Header { id, line };
        let index = self.heads.partition_point(|h| h.line <= header.line);
        self.heads.insert(index, header);
        self.selected = index;
        self.selection = (0, 0);
        Ok(index)
    }
    pub fn delete(&mut self) -> bool {
        if self.selected >= self.heads.len() {
            return false;
        }
        let h = self.heads.remove(self.selected);
        self.bodies.remove(&h.id);
        self.selected = self.selected.min(self.heads.len().saturating_sub(1));
        self.selection = (0, 0);
        true
    }
    pub fn rename(&mut self, title: &str) -> Result<(), &'static str> {
        let raw = title_limit(title).ok_or("invalid card title")?;
        if self.selected >= self.heads.len() {
            return Err("no card");
        }
        let mut h = self.heads.remove(self.selected);
        h.line = [0; 41];
        h.line[..raw.len()].copy_from_slice(&raw);
        let index = self.heads.partition_point(|prev| prev.line <= h.line);
        self.heads.insert(index, h);
        self.selected = index;
        self.selection = (0, 0);
        Ok(())
    }
    pub fn goto(&mut self, query: &str) -> bool {
        let Some(q) = latin(query) else {
            return false;
        };
        if q.is_empty() || q.len() > 39 {
            return false;
        }
        let found = self
            .heads
            .iter()
            .position(|h| h.line[..q.len()].eq_ignore_ascii_case(&q));
        found.is_some_and(|i| self.select(i))
    }
    pub fn find(&mut self, query: &str, reverse: bool, case_sensitive: bool, repeat: bool) -> bool {
        let Some(q) = latin(query) else {
            return false;
        };
        let count = self.heads.len();
        if q.is_empty() || q.len() > 39 || count == 0 {
            return false;
        }
        self.last_search = query.into();
        let current = self.selected.min(count - 1);
        let selection = self.selection;
        // Search the remainder of the current card, then each other card once,
        // and finally the unsearched portion of the starting card.
        let mut found = None;
        for step in 0..=count {
            let idx = if reverse {
                (current + count - step % count) % count
            } else {
                (current + step) % count
            };
            let body = self
                .bodies
                .get(&self.heads[idx].id)
                .and_then(|s| latin(s))
                .unwrap_or_default();
            if q.len() > body.len() {
                continue;
            }
            let match_at = |pos: usize| {
                let candidate = &body[pos..pos + q.len()];
                if case_sensitive {
                    candidate == q.as_slice()
                } else {
                    candidate.eq_ignore_ascii_case(&q)
                }
            };
            let limit = body.len() - q.len() + 1;
            let (lo, hi) = if reverse {
                let cut = if repeat {
                    usize::from(selection.0)
                } else {
                    usize::from(selection.1) + 1
                };
                if step == 0 {
                    (0, cut.min(limit))
                } else if step == count {
                    (cut.min(limit), limit)
                } else {
                    (0, limit)
                }
            } else {
                let cut = if repeat {
                    usize::from(selection.1)
                } else {
                    usize::from(selection.0)
                };
                if step == 0 {
                    (cut.min(limit), limit)
                } else if step == count {
                    (0, cut.min(limit))
                } else {
                    (0, limit)
                }
            };
            let pos = if reverse {
                (lo..hi).rev().find(|p| match_at(*p))
            } else {
                (lo..hi).find(|p| match_at(*p))
            };
            if let Some(p) = pos {
                found = Some((idx, p));
                break;
            }
        }
        if let Some((idx, p)) = found {
            self.selected = idx;
            self.selection = (p as u16, (p + q.len()) as u16);
            true
        } else {
            false
        }
    }
    pub fn repeat(&mut self, reverse: bool, case_sensitive: bool) -> bool {
        let q = self.last_search.clone();
        self.find(&q, reverse, case_sensitive, true)
    }
    pub fn edit(&mut self, c: char) -> bool {
        let Some(h) = self.heads.get(self.selected) else {
            return false;
        };
        let body = self.bodies.entry(h.id).or_default();
        let mut chars = body.chars().collect::<Vec<_>>();
        let (mut lo, hi) = (
            usize::from(self.selection.0).min(chars.len()),
            usize::from(self.selection.1).min(chars.len()),
        );
        if lo > hi {
            return false;
        }
        chars.drain(lo..hi);
        if c == '\u{8}' {
            if lo == hi && lo > 0 {
                lo -= 1;
                chars.remove(lo);
            }
        } else if c == '\n' || c == '\t' || (!c.is_control() && c as u32 <= 255) {
            chars.insert(lo, c);
            lo += 1;
        } else {
            return false;
        }
        let s = chars.into_iter().collect::<String>();
        if body_limit(&s).is_none() {
            return false;
        }
        *body = s;
        self.selection = (lo as u16, lo as u16);
        true
    }
    pub fn caret_end(&mut self) {
        let n = self
            .current()
            .map(|e| e.body.chars().count() as u16)
            .unwrap_or(0);
        self.selection = (n, n);
    }
}
/// Strict text-only MGC/RRG compatibility. Graphics and OLE records are not
/// interpreted or silently discarded.
pub fn parse_crd(bytes: &[u8]) -> Result<Cardfile, &'static str> {
    if bytes.len() > 1024 * 1024 || bytes.len() < 5 {
        return Err("invalid CRD size");
    }
    let count_offset = match &bytes[..3] {
        b"MGC" => 3,
        b"RRG" => 7,
        _ => return Err("unsupported CRD signature"),
    };
    fn word(b: &[u8], p: usize) -> Result<u16, &'static str> {
        Ok(u16::from_le_bytes(
            b.get(p..p + 2).ok_or("truncated CRD")?.try_into().unwrap(),
        ))
    }
    fn long(b: &[u8], p: usize) -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(
            b.get(p..p + 4).ok_or("truncated CRD")?.try_into().unwrap(),
        ))
    }
    let count = word(bytes, count_offset)? as usize;
    let head = count_offset + 2;
    let floor = head + count * 52;
    if count > 512 || floor > bytes.len() {
        return Err("invalid CRD header table");
    }
    let mut seen = Vec::<(usize, usize)>::new();
    let mut c = Cardfile::default();
    for i in 0..count {
        let h = head + i * 52;
        let off = long(bytes, h + 6)? as usize;
        if off < floor || off.checked_add(4).is_none_or(|e| e > bytes.len()) {
            return Err("invalid card data offset");
        }
        if word(bytes, off)? != 0 {
            return Err("embedded card artwork/OLE unsupported");
        }
        let len = word(bytes, off + 2)? as usize;
        let end = off + 4 + len;
        if len > 450 || end > bytes.len() || seen.iter().any(|(a, b)| off < *b && end > *a) {
            return Err("invalid/overlapping text card data");
        }
        seen.push((off, end));
        let title = &bytes[h + 11..h + 52];
        let n = title
            .iter()
            .position(|b| *b == 0)
            .ok_or("unterminated card title")?;
        let body = text(&bytes[off + 4..end]).replace("\r\n", "\n");
        c.add(&text(&title[..n]), &body)?;
    }
    Ok(c)
}
pub fn read_crd(path: impl AsRef<Path>) -> Result<Cardfile, Box<dyn std::error::Error>> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut b)?;
    Ok(parse_crd(&b)?)
}
pub fn encode_mgc(file: &Cardfile) -> Result<Vec<u8>, &'static str> {
    let entries = file.entries();
    if entries.len() > 512 {
        return Err("card count limit");
    }
    let mut out = vec![0u8; 5 + 52 * entries.len()];
    out[..3].copy_from_slice(b"MGC");
    out[3..5].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    for (i, e) in entries.iter().enumerate() {
        let title = title_limit(&e.title).ok_or("invalid title")?;
        let normalized = e.body.replace("\r\n", "\n").replace('\n', "\r\n");
        let body = body_limit(&normalized).ok_or("body too long for CRD")?;
        let h = 5 + i * 52;
        let off = out.len() as u32;
        out[h + 6..h + 10].copy_from_slice(&off.to_le_bytes());
        out[h + 11..h + 11 + title.len()].copy_from_slice(&title);
        out.extend([0, 0]);
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend(body);
    }
    Ok(out)
}
pub fn save_new(file: &Cardfile, path: impl AsRef<Path>) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let data = encode_mgc(file)?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(&data)?;
    f.sync_all()?;
    Ok(())
}
pub fn proof() {
    let mut c = Cardfile::default();
    c.add("Zebra", "last alpha").unwrap();
    c.add("Apple", "First Alpha then alpha").unwrap();
    c.add("Mango", "mango body").unwrap();
    assert_eq!(
        c.entries()
            .iter()
            .map(|e| e.title.as_str())
            .collect::<Vec<_>>(),
        ["Apple", "Mango", "Zebra"]
    );
    c.select(0);
    assert!(c.find("alpha", false, false, false));
    assert_eq!(c.selection(), (6, 11));
    assert!(c.repeat(false, false));
    assert_eq!(c.selection(), (17, 22));
    assert!(c.repeat(false, false));
    assert_eq!(c.current().unwrap().title, "Zebra");
    assert_eq!(c.selection(), (5, 10));
    assert!(c.repeat(true, false));
    assert_eq!(c.current().unwrap().title, "Apple");
    assert_eq!(c.selection(), (17, 22));
    assert!(c.goto("MAN"));
    assert_eq!(c.current().unwrap().title, "Mango");
    assert!(c.rename("Aardvark").is_ok());
    assert_eq!(c.current().unwrap().title, "Aardvark");
    assert!(!c.find("no-match", false, false, false));
    assert!(c.delete());
    assert_eq!(c.entries().len(), 2);
    let d = encode_mgc(&c).unwrap();
    let c2 = parse_crd(&d).unwrap();
    assert_eq!(
        c.entries()
            .iter()
            .map(|e| (&e.title, &e.body))
            .collect::<Vec<_>>(),
        c2.entries()
            .iter()
            .map(|e| (&e.title, &e.body))
            .collect::<Vec<_>>()
    );
    let mut bad = d.clone();
    bad[11..15].copy_from_slice(&0u32.to_le_bytes());
    assert!(parse_crd(&bad).is_err());
}
#[cfg(test)]
mod tests {
    #[test]
    fn original() {
        super::proof();
    }
}
