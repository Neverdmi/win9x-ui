//! Native host adapter for the original locally compiled Program Manager group routines.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, CStr, CString},
    path::Path,
    ptr,
    sync::Mutex,
};

#[repr(C)]
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    pub fn width(self) -> i32 {
        self.right - self.left
    }
    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
    pub fn empty(self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.left && p.y >= self.top && p.x < self.right && p.y < self.bottom
    }
    pub fn intersection(self, b: Self) -> Option<Self> {
        let r = Self::new(
            self.left.max(b.left),
            self.top.max(b.top),
            self.right.min(b.right),
            self.bottom.min(b.bottom),
        );
        (!r.empty()).then_some(r)
    }
}
#[repr(C)]
struct Node {
    next: *mut Node,
    index: i32,
    icon: Rect,
    title: Rect,
}
#[repr(C)]
struct Group {
    hwnd: u32,
    first: *mut Node,
}
#[repr(C)]
struct Placement {
    length: u32,
    normal: Rect,
}
extern "C" {
    fn MakeFirstItemLast(g: *mut Group) -> *mut Node;
    fn ItemHitTest(g: *mut Group, p: Point) -> *mut Node;
    fn BringItemToTop(g: *mut Group, n: *mut Node, update: i32);
    fn ComputeIconPosition(
        g: *mut Group,
        p: Point,
        icon: *mut Rect,
        title: *mut Rect,
        text: *const c_char,
    );
}

#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub width: i32,
    pub height: i32,
    pub icon_w: i32,
    pub icon_h: i32,
    pub cell_w: i32,
    pub cell_h: i32,
    pub padding: i32,
    pub border: i32,
    pub glyph_w: i32,
    pub line_h: i32,
    pub wrap: bool,
}
impl Default for Metrics {
    fn default() -> Self {
        Self {
            width: 420,
            height: 260,
            icon_w: 32,
            icon_h: 32,
            cell_w: 100,
            cell_h: 80,
            padding: 4,
            border: 1,
            glyph_w: 6,
            line_h: 13,
            wrap: true,
        }
    }
}
impl Metrics {
    fn valid(self) -> bool {
        (100..=4096).contains(&self.width)
            && (100..=4096).contains(&self.height)
            && (1..=128).contains(&self.icon_w)
            && (1..=128).contains(&self.icon_h)
            && (self.icon_w..=256).contains(&self.cell_w)
            && (self.icon_h..=256).contains(&self.cell_h)
            && (0..=16).contains(&self.padding)
            && (0..=8).contains(&self.border)
            && (1..=32).contains(&self.glyph_w)
            && (1..=64).contains(&self.line_h)
            && self.cell_w > 2 * self.padding + self.glyph_w
    }
}

struct Host {
    metrics: Metrics,
    regions: BTreeMap<u32, Vec<Rect>>,
    next: u32,
    changes: Vec<Rect>,
}
thread_local! {static HOST:RefCell<Option<Host>>=const {RefCell::new(None)};}
static SERIAL: Mutex<()> = Mutex::new(());
fn host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with(|h| f(h.borrow_mut().as_mut().expect("active group operation")))
}
fn with_host<R>(m: Metrics, f: impl FnOnce() -> R) -> (R, Vec<Rect>) {
    let _lock = SERIAL.lock().unwrap();
    // Native C globals are serialized with the current host metric block.
    unsafe {
        cxIconSpace = m.icon_w;
        cyIconSpace = m.icon_h;
        cxArrange = m.cell_w;
        cyArrange = m.cell_h;
        cxOffset = m.padding;
        dyBorder = m.border;
        bIconTitleWrap = i32::from(m.wrap);
        hFontTitle = 1;
    }
    HOST.with(|h| {
        *h.borrow_mut() = Some(Host {
            metrics: m,
            regions: BTreeMap::new(),
            next: 1,
            changes: vec![],
        })
    });
    let r = f();
    let h = HOST.with(|h| h.borrow_mut().take().unwrap());
    (r, h.changes)
}
#[no_mangle]
static mut cxIconSpace: i32 = 32;
#[no_mangle]
static mut cyIconSpace: i32 = 32;
#[no_mangle]
static mut cxArrange: i32 = 100;
#[no_mangle]
static mut cyArrange: i32 = 80;
#[no_mangle]
static mut cxOffset: i32 = 4;
#[no_mangle]
static mut dyBorder: i32 = 1;
#[no_mangle]
static mut bIconTitleWrap: i32 = 1;
#[no_mangle]
static mut hFontTitle: u32 = 1;

// C entry points are private to the locally linked object; their raw pointer
// contracts are satisfied only by the owned native group and C stack.
#[no_mangle]
unsafe extern "C" fn PtInRect(a: *const Rect, p: Point) -> i32 {
    i32::from((*a).contains(p))
}
#[no_mangle]
unsafe extern "C" fn IntersectRect(out: *mut Rect, a: *const Rect, b: *const Rect) -> i32 {
    let intersection = (*a).intersection(*b);
    out.write(intersection.unwrap_or_default());
    i32::from(intersection.is_some())
}
#[no_mangle]
unsafe extern "C" fn OffsetRect(a: *mut Rect, x: i32, y: i32) -> i32 {
    (*a).left += x;
    (*a).right += x;
    (*a).top += y;
    (*a).bottom += y;
    1
}
#[no_mangle]
unsafe extern "C" fn SetRect(a: *mut Rect, l: i32, t: i32, r: i32, b: i32) -> i32 {
    a.write(Rect::new(l, t, r, b));
    1
}
#[no_mangle]
unsafe extern "C" fn IsRectEmpty(a: *const Rect) -> i32 {
    i32::from((*a).empty())
}
#[no_mangle]
extern "C" fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> u32 {
    host(|h| {
        let id = h.next;
        h.next += 1;
        let r = Rect::new(l, t, r, b);
        h.regions
            .insert(id, if r.empty() { vec![] } else { vec![r] });
        id
    })
}
#[no_mangle]
extern "C" fn SetRectRgn(id: u32, l: i32, t: i32, r: i32, b: i32) -> i32 {
    host(|h| {
        if let Some(v) = h.regions.get_mut(&id) {
            v.clear();
            let r = Rect::new(l, t, r, b);
            if !r.empty() {
                v.push(r)
            };
            1
        } else {
            0
        }
    })
}
#[no_mangle]
extern "C" fn CombineRgn(out: u32, a: u32, b: u32, mode: i32) -> i32 {
    host(|h| {
        if mode != 2 {
            return 0;
        }
        let Some(mut v) = h.regions.get(&a).cloned() else {
            return 0;
        };
        let Some(w) = h.regions.get(&b) else {
            return 0;
        };
        v.extend_from_slice(w);
        let kind = match v.len() {
            0 => 1,
            1 => 2,
            _ => 3,
        };
        h.regions.insert(out, v);
        kind
    })
}
#[no_mangle]
extern "C" fn DeleteObject(r: u32) -> i32 {
    host(|h| i32::from(h.regions.remove(&r).is_some()))
}
#[no_mangle]
extern "C" fn InvalidateRgn(_: u32, r: u32, _erase: i32) -> i32 {
    host(|h| {
        if let Some(v) = h.regions.get(&r) {
            h.changes.extend_from_slice(v);
            1
        } else {
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn InvalidateRect(_: u32, r: *const Rect, _erase: i32) -> i32 {
    host(|h| h.changes.push(*r));
    1
}
// The current native viewport is a normal, unscrolled child window.
#[no_mangle]
extern "C" fn GetWindowLong(_: u32, _: i32) -> u32 {
    0
}
#[no_mangle]
unsafe extern "C" fn GetWindowPlacement(_: u32, p: *mut Placement) -> i32 {
    (*p).normal = host(|h| Rect::new(0, 0, h.metrics.width, h.metrics.height));
    1
}
#[no_mangle]
unsafe extern "C" fn GetClientRect(_: u32, r: *mut Rect) -> i32 {
    r.write(host(|h| Rect::new(0, 0, h.metrics.width, h.metrics.height)));
    1
}
#[no_mangle]
extern "C" fn GetScrollPos(_: u32, _: i32) -> i32 {
    0
}
#[no_mangle]
unsafe extern "C" fn GetScrollRange(_: u32, _: i32, lo: *mut i32, hi: *mut i32) -> i32 {
    lo.write(0);
    hi.write(0);
    1
}
#[no_mangle]
unsafe extern "C" fn lstrlen(s: *const c_char) -> i32 {
    CStr::from_ptr(s).to_bytes().len() as i32
}
#[no_mangle]
extern "C" fn GetDC(_: u32) -> u32 {
    1
}
#[no_mangle]
extern "C" fn SelectObject(_: u32, _: u32) -> u32 {
    1
}
#[no_mangle]
extern "C" fn ReleaseDC(_: u32, _: u32) -> i32 {
    1
}

pub fn title_lines(text: &str, max_chars: usize, wrap: bool) -> Vec<String> {
    if !wrap {
        return vec![text.to_string()];
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > max_chars {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}
// The original routine asks GDI to calculate the title rectangle. The Rust
// host supplies measured fixed-width font metrics; no original GDI engine is
// linked yet.
#[no_mangle]
unsafe extern "C" fn DrawText(
    _: u32,
    text: *const c_char,
    n: i32,
    r: *mut Rect,
    flags: u32,
) -> i32 {
    let raw = if n < 0 {
        CStr::from_ptr(text).to_bytes()
    } else {
        std::slice::from_raw_parts(text.cast::<u8>(), n as usize)
    };
    let title = String::from_utf8_lossy(raw);
    host(|h| {
        let m = h.metrics;
        let cols = (((*r).right - (*r).left) / m.glyph_w).max(1) as usize;
        let lines = title_lines(&title, cols, flags & 0x20 == 0);
        let width = lines.iter().map(|s| s.chars().count()).max().unwrap_or(0) as i32 * m.glyph_w;
        (*r).right = (*r).left + width;
        (*r).bottom = (*r).top + lines.len() as i32 * m.line_h;
        lines.len() as i32 * m.line_h
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub id: u16,
    pub icon: Rect,
    pub title_rect: Rect,
    pub name: String,
    pub command: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupFileItem {
    pub id: u16,
    pub point: Point,
    pub name: String,
    pub command: String,
    pub icon_path: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupFile {
    pub title: String,
    pub items: Vec<GroupFileItem>,
}

/// Bounded reader for 16-bit PMCC program-group segments. Optional tags and
/// bitmap payloads are not interpreted. Commands are data, never executed.
pub fn parse_group(data: &[u8]) -> Result<GroupFile, &'static str> {
    if data.len() < 34 || data.len() > 65535 || &data[..4] != b"PMCC" {
        return Err("unsupported group header");
    }
    fn word(b: &[u8], off: usize) -> Result<u16, &'static str> {
        Ok(u16::from_le_bytes(
            b.get(off..off + 2)
                .ok_or("truncated field")?
                .try_into()
                .unwrap(),
        ))
    }
    let len = word(data, 6)? as usize;
    if len < 34 || len > data.len() {
        return Err("invalid group segment size");
    }
    let b = &data[..len];
    let n = word(b, 32)? as usize;
    if n > 512 || 34 + 2 * n > len {
        return Err("invalid item table");
    }
    let floor = 34 + 2 * n;
    let string = |ptr: u16| -> Result<String, &'static str> {
        let p = ptr as usize;
        if p < floor || p >= len {
            return Err("string pointer outside payload");
        }
        let raw = &b[p..];
        let end = raw
            .iter()
            .position(|x| *x == 0)
            .ok_or("unterminated group string")?;
        if end > 255 {
            return Err("group text too long");
        }
        // The group format uses an ANSI code page. Preserve all bytes, with
        // a Latin-1 fallback pending configurable Windows code-page decoding.
        Ok(raw[..end].iter().map(|x| char::from(*x)).collect())
    };
    let title = string(word(b, 22)?)?;
    let mut items = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for id in 0..n {
        let p = word(b, 34 + id * 2)? as usize;
        if p == 0 {
            continue;
        }
        if p < floor || p + 24 > len || !seen.insert(p) {
            return Err("invalid or duplicate item record");
        }
        for (size_off, ptr_off) in [(6, 12), (8, 14), (10, 16)] {
            let size = word(b, p + size_off)? as usize;
            let off = word(b, p + ptr_off)? as usize;
            if size > 0 && (off < floor || off + size > len) {
                return Err("invalid icon payload");
            }
        }
        let item = GroupFileItem {
            id: id as u16,
            point: Point {
                x: word(b, p)? as i16 as i32,
                y: word(b, p + 2)? as i16 as i32,
            },
            name: string(word(b, p + 18)?)?,
            command: string(word(b, p + 20)?)?,
            icon_path: string(word(b, p + 22)?)?,
        };
        items.push(item);
    }
    Ok(GroupFile { title, items })
}
pub fn read_group(path: impl AsRef<Path>) -> Result<GroupFile, Box<dyn std::error::Error>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?.take(65536);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(parse_group(&bytes)?)
}

struct Owned {
    node: Box<Node>,
    name: String,
    command: String,
}
pub struct GroupLayout {
    group: Group,
    items: Vec<Owned>,
    metrics: Metrics,
    invalidated: Vec<Rect>,
}
impl GroupLayout {
    pub fn new(metrics: Metrics) -> Result<Self, &'static str> {
        if !metrics.valid() {
            return Err("unsupported geometry");
        }
        Ok(Self {
            group: Group {
                hwnd: 1,
                first: ptr::null_mut(),
            },
            items: vec![],
            metrics,
            invalidated: vec![],
        })
    }
    pub fn from_file(file: &GroupFile, metrics: Metrics) -> Result<Self, &'static str> {
        let mut group = Self::new(metrics)?;
        for i in &file.items {
            group.add(i.id, &i.name, &i.command, i.point)?;
        }
        Ok(group)
    }
    pub fn add(
        &mut self,
        id: u16,
        name: &str,
        command: &str,
        point: Point,
    ) -> Result<(), &'static str> {
        if self.items.len() >= 512 || self.items.iter().any(|i| i.node.index == id as i32) {
            return Err("duplicate or too many items");
        }
        if name.is_empty()
            || name.len() > 255
            || !(-4096..=4096).contains(&point.x)
            || !(-4096..=4096).contains(&point.y)
        {
            return Err("invalid item title or coordinate");
        }
        let c = CString::new(name).map_err(|_| "NUL in title")?;
        let mut item = Owned {
            node: Box::new(Node {
                next: ptr::null_mut(),
                index: id as i32,
                icon: Rect::default(),
                title: Rect::default(),
            }),
            name: name.into(),
            command: command.into(),
        };
        let raw: *mut Node = &mut *item.node;
        if self.group.first.is_null() {
            self.group.first = raw;
        } else {
            let mut tail = self.group.first;
            unsafe {
                while !(*tail).next.is_null() {
                    tail = (*tail).next;
                }
                (*tail).next = raw;
            }
        }
        self.items.push(item);
        let g = &mut self.group;
        let (_, damage) = with_host(self.metrics, || unsafe {
            ComputeIconPosition(g, point, &mut (*raw).icon, &mut (*raw).title, c.as_ptr())
        });
        self.invalidated = damage;
        Ok(())
    }
    pub fn hit(&mut self, p: Point) -> Option<u16> {
        let g = &mut self.group;
        let (raw, _) = with_host(self.metrics, || unsafe { ItemHitTest(g, p) });
        self.items
            .iter()
            .find(|i| ptr::eq(&*i.node, raw))
            .map(|i| i.node.index as u16)
    }
    pub fn select(&mut self, id: u16) -> Result<(), &'static str> {
        let raw = &mut *self
            .items
            .iter_mut()
            .find(|i| i.node.index == id as i32)
            .ok_or("unknown item")?
            .node as *mut Node;
        let g = &mut self.group;
        let (_, damage) = with_host(self.metrics, || unsafe { BringItemToTop(g, raw, 1) });
        self.invalidated = damage;
        Ok(())
    }
    pub fn rotate_selection(&mut self) -> Option<u16> {
        let g = &mut self.group;
        let (raw, _) = with_host(self.metrics, || unsafe { MakeFirstItemLast(g) });
        self.items
            .iter()
            .find(|i| ptr::eq(&*i.node, raw))
            .map(|i| i.node.index as u16)
    }
    pub fn positions(&self) -> Vec<ItemInfo> {
        let mut out = vec![];
        let mut p = self.group.first;
        while !p.is_null() && out.len() < self.items.len() {
            let Some(i) = self.items.iter().find(|i| ptr::eq(&*i.node, p)) else {
                break;
            };
            out.push(ItemInfo {
                id: i.node.index as u16,
                icon: i.node.icon,
                title_rect: i.node.title,
                name: i.name.clone(),
                command: i.command.clone(),
            });
            p = i.node.next;
        }
        out
    }
    pub fn damage(&self) -> &[Rect] {
        &self.invalidated
    }
}
pub fn proof() -> Result<(), Box<dyn std::error::Error>> {
    let mut g = GroupLayout::new(Metrics::default())?;
    assert!(g.hit(Point { x: 0, y: 0 }).is_none());
    assert_eq!(g.rotate_selection(), None);
    for id in 0..5 {
        g.add(id, &format!("App {id}"), "example", Point { x: -1, y: 0 })?;
    }
    let pos = g.positions();
    assert_eq!(pos.len(), 5);
    assert_eq!(pos[0].icon.left, 38);
    assert_eq!(pos[1].icon.left, 138);
    assert_eq!(pos[4].icon.top, 80);
    for i in &pos {
        assert_eq!(
            g.hit(Point {
                x: i.icon.left + 1,
                y: i.icon.top + 1
            }),
            Some(i.id)
        );
    }
    assert_eq!(g.rotate_selection(), Some(0));
    assert_eq!(g.positions()[0].id, 1);
    g.select(4)?;
    assert_eq!(g.positions()[0].id, 4);
    assert!(g.damage().len() >= 2);
    // Two explicitly overlapping stored positions: C hit testing follows
    // the original list order, and the C raise operation changes that order.
    let mut z = GroupLayout::new(Metrics::default())?;
    for id in 1..=2 {
        z.add(id, "Overlap", "", Point { x: 5, y: 5 })?;
    }
    assert_eq!(z.hit(Point { x: 6, y: 6 }), Some(1));
    z.select(2)?;
    assert_eq!(z.hit(Point { x: 6, y: 6 }), Some(2));
    assert!(z.damage().len() >= 3);
    assert_eq!(z.rotate_selection(), Some(2));
    assert_eq!(z.hit(Point { x: 6, y: 6 }), Some(1));
    let mut lone = GroupLayout::new(Metrics::default())?;
    lone.add(9, "One", "", Point { x: 0, y: 0 })?;
    // The original function leaves a singleton intact but returns NULL.
    assert_eq!(lone.rotate_selection(), None);
    assert_eq!(lone.positions().len(), 1);
    Ok(())
}

/// A classic DIB icon loaded at runtime. Neither artwork nor original
/// resource files are bundled. Pixels retain the legacy AND/XOR masks so
/// background-dependent pixels remain correct.
#[derive(Clone, Debug)]
pub struct IconImage {
    pub width: usize,
    pub height: usize,
    pub and_mask: Vec<bool>,
    pub xor_rgb: Vec<[u8; 3]>,
}
impl IconImage {
    pub fn rgb(&self, x: usize, y: usize, background: [u8; 3]) -> [u8; 3] {
        let i = y * self.width + x;
        let and = if self.and_mask[i] { background } else { [0; 3] };
        [
            and[0] ^ self.xor_rgb[i][0],
            and[1] ^ self.xor_rgb[i][1],
            and[2] ^ self.xor_rgb[i][2],
        ]
    }
}
pub fn parse_ico(data: &[u8]) -> Result<IconImage, &'static str> {
    fn w(b: &[u8], i: usize) -> Option<usize> {
        Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
    }
    fn d(b: &[u8], i: usize) -> Option<usize> {
        Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
    }
    if w(data, 0) != Some(0) || w(data, 2) != Some(1) {
        return Err("not a classic ICO");
    }
    let count = w(data, 4).ok_or("truncated icon")?;
    if count == 0 || count > 128 || 6 + count * 16 > data.len() {
        return Err("bad icon table");
    }
    let mut best: Option<(usize, IconImage)> = None;
    for i in 0..count {
        let e = 6 + i * 16;
        let Some(size) = d(data, e + 8) else {
            continue;
        };
        let Some(start) = d(data, e + 12) else {
            continue;
        };
        let Some(b) = start.checked_add(size).and_then(|end| data.get(start..end)) else {
            continue;
        };
        if d(b, 0) != Some(40) || w(b, 12) != Some(1) || d(b, 16) != Some(0) {
            continue;
        }
        let (Some(width), Some(dual), Some(bpp)) = (d(b, 4), d(b, 8), w(b, 14)) else {
            continue;
        };
        if width == 0
            || width > 128
            || dual == 0
            || dual > 256
            || dual % 2 != 0
            || ![1, 4, 8].contains(&bpp)
        {
            continue;
        }
        let height = dual / 2;
        let colors = d(b, 32).filter(|n| *n > 0).unwrap_or(1usize << bpp);
        if colors > 1usize << bpp {
            continue;
        }
        let base = 40 + 4 * colors;
        let xs = (width * bpp + 31) / 32 * 4;
        let ms = (width + 31) / 32 * 4;
        let and = base + xs * height;
        if and + ms * height > b.len() {
            continue;
        }
        let mut out = IconImage {
            width,
            height,
            and_mask: Vec::new(),
            xor_rgb: Vec::new(),
        };
        let mut valid = true;
        for y in 0..height {
            let row = height - 1 - y;
            for x in 0..width {
                let bits = b[base + row * xs + x * bpp / 8];
                let shift = 8 - bpp - (x * bpp) % 8;
                let index = ((bits >> shift) as usize) & ((1usize << bpp) - 1);
                if index >= colors {
                    valid = false;
                    break;
                }
                let p = 40 + 4 * index;
                out.xor_rgb.push([b[p + 2], b[p + 1], b[p]]);
                out.and_mask
                    .push(b[and + row * ms + x / 8] & (0x80 >> (x % 8)) != 0);
            }
            if !valid {
                break;
            }
        }
        let score = (if width == 32 && height == 32 { 100 } else { 0 }) + bpp;
        if valid && best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, out));
        }
    }
    best.map(|b| b.1).ok_or("unsupported icon image")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_geometry() {
        proof().unwrap();
    }
    #[test]
    fn group_parser_rejects_pointer_errors() {
        let mut b = vec![0u8; 34];
        b[..4].copy_from_slice(b"PMCC");
        b[6..8].copy_from_slice(&34u16.to_le_bytes());
        assert!(parse_group(&b).is_err());
        assert!(parse_ico(&[0, 0, 1, 0, 1, 0]).is_err());
    }
}

/// Linux applications are opted in by explicit local argv mappings. A legacy
/// group command is never passed to a shell or treated as a Linux executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub executable: std::path::PathBuf,
    pub args: Vec<String>,
}
#[derive(Debug, Default)]
pub struct LaunchMap(BTreeMap<u16, LaunchCommand>);
impl LaunchMap {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        if text.len() > 65536 {
            return Err("launch map too large");
        }
        let mut out = BTreeMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let id = fields
                .next()
                .ok_or("missing id")?
                .parse::<u16>()
                .map_err(|_| "invalid id")?;
            let executable = std::path::PathBuf::from(fields.next().ok_or("missing executable")?);
            let args = fields.map(str::to_owned).collect::<Vec<_>>();
            if !executable.is_absolute()
                || executable.as_os_str().to_string_lossy().contains('\0')
                || args.len() > 64
                || args.iter().any(|a| a.contains('\0') || a.len() > 4096)
            {
                return Err("invalid explicit launch command");
            }
            if out.len() >= 512 || out.insert(id, LaunchCommand { executable, args }).is_some() {
                return Err("duplicate or too many launch targets");
            }
        }
        Ok(Self(out))
    }
    pub fn read(path: impl AsRef<Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let path = path.as_ref();
        if std::fs::metadata(path)?.len() > 65536 {
            return Err("launch map too large".into());
        }
        Ok(Self::parse(&std::fs::read_to_string(path)?)?)
    }
    pub fn ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.0.keys().copied()
    }
    pub fn command(&self, id: u16) -> Option<&LaunchCommand> {
        self.0.get(&id)
    }
    pub fn launch(&self, id: u16) -> std::io::Result<Option<std::process::Child>> {
        let Some(spec) = self.command(id) else {
            return Ok(None);
        };
        Ok(Some(
            std::process::Command::new(&spec.executable)
                .args(&spec.args)
                .spawn()?,
        ))
    }
}

#[cfg(test)]
mod parser_tests {
    use super::*;
    #[test]
    fn launch_map_preserves_argv() {
        #[cfg(unix)]
        let absolute = "/bin/echo";
        #[cfg(windows)]
        let absolute = "C:\\Windows\\System32\\notepad.exe";
        let map =
            LaunchMap::parse(&format!("2\t{absolute}\twith spaces\tliteral;value\n")).unwrap();
        assert_eq!(
            map.command(2).unwrap().args,
            ["with spaces", "literal;value"]
        );
        assert!(LaunchMap::parse("1\trelative exe\n").is_err());
        assert!(LaunchMap::parse(&format!("2\t{absolute}\n2\t{absolute}")).is_err());
        assert!(map.command(3).is_none());
    }
    #[test]
    fn group_parser_valid_segment() {
        let mut b = vec![0u8; 60];
        fn set(b: &mut [u8], p: usize, v: u16) {
            b[p..p + 2].copy_from_slice(&v.to_le_bytes());
        }
        fn str_at(b: &mut Vec<u8>, v: &str) -> u16 {
            let p = b.len();
            b.extend_from_slice(v.as_bytes());
            b.push(0);
            p as u16
        }
        b[..4].copy_from_slice(b"PMCC");
        set(&mut b, 32, 1);
        set(&mut b, 34, 36);
        set(&mut b, 36, 12);
        set(&mut b, 38, 24);
        let title = str_at(&mut b, "Group");
        set(&mut b, 22, title);
        let name = str_at(&mut b, "Item");
        set(&mut b, 54, name);
        let command = str_at(&mut b, "legacy.exe");
        set(&mut b, 56, command);
        let icon = str_at(&mut b, "legacy.ico");
        set(&mut b, 58, icon);
        let size = b.len() as u16;
        set(&mut b, 6, size);
        let file = parse_group(&b).unwrap();
        assert_eq!(file.title, "Group");
        assert_eq!(file.items[0].point, Point { x: 12, y: 24 });
        assert_eq!(file.items[0].command, "legacy.exe");
        set(&mut b, 54, size);
        assert!(parse_group(&b).is_err());
    }
}
