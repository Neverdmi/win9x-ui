//! Local File Manager native platform adapter. New Rust code only.
use std::cmp::Ordering;
use std::ffi::{CString, OsStr};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use win31_linux::abi::Defines;
use win31_linux::model::{Action, Rect, State, BAR_H};
use win31_linux::resource::{parse_menu, Menu};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;

type R<T> = Result<T, Box<dyn std::error::Error>>;
#[path = "winfile_tree.rs"]
mod winfile_tree;
use winfile_tree::Tree;
#[path = "winfile_details.rs"]
mod winfile_details;
use winfile_details::ViewIds;
#[path = "file_edit_viewport.rs"]
mod viewport;
#[path = "winfile_fs.rs"]
mod winfile_fs;
use winfile_fs::{Object, Operation, Plan};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panes {
    Both,
    Tree,
    Directory,
}
const MAX_ENTRIES: usize = 8192;
const ROW_HEIGHT: i16 = 20;

#[repr(C)]
#[derive(Clone)]
struct Dta {
    length: u32,
    time: u16,
    date: u16,
    attrib: u16,
    name: [u8; 256],
}
const _: () = assert!(std::mem::size_of::<Dta>() == 268);
const _: () = assert!(std::mem::offset_of!(Dta, time) == 4);
const _: () = assert!(std::mem::offset_of!(Dta, name) == 10);
#[derive(Clone, Copy)]
struct Ids {
    dir: u16,
    parent: u16,
    sort: [u16; 4],
    by: [u16; 4],
    open: u16,
    exit: u16,
    refresh: u16,
    details: u16,
    name: u16,
}
impl Ids {
    fn load(source: &Path) -> R<Self> {
        let a = Defines::read(source.join("WINFILE.H"))?;
        let b = Defines::read(source.join("WFDLGS.H"))?;
        let val = |d: &Defines, n: &str| -> R<u16> {
            d.resolve(n).ok_or_else(|| format!("missing {n}").into())
        };
        Ok(Self {
            dir: val(&a, "ATTR_DIR")?,
            parent: val(&a, "ATTR_PARENT")?,
            sort: [
                val(&b, "IDD_NAME")?,
                val(&b, "IDD_TYPE")?,
                val(&b, "IDD_SIZE")?,
                val(&b, "IDD_DATE")?,
            ],
            by: [
                val(&a, "IDM_BYNAME")?,
                val(&a, "IDM_BYTYPE")?,
                val(&a, "IDM_BYSIZE")?,
                val(&a, "IDM_BYDATE")?,
            ],
            open: val(&a, "IDM_OPEN")?,
            exit: val(&a, "IDM_EXIT")?,
            refresh: val(&a, "IDM_REFRESH")?,
            details: val(&a, "IDM_VDETAILS")?,
            name: val(&a, "IDM_VNAME")?,
        })
    }
}
fn name_bytes(name: &OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        name.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        name.to_string_lossy().as_bytes().to_vec()
    }
}
fn glob(text: &[u8], pattern: &[u8]) -> bool {
    // Greedy wildcard matcher with a single saved star, no recursion.
    let (mut i, mut j, mut star, mut consumed) = (0, 0, None, 0);
    while i < text.len() {
        if j < pattern.len() && (pattern[j] == b'?' || pattern[j].eq_ignore_ascii_case(&text[i])) {
            i += 1;
            j += 1;
        } else if j < pattern.len() && pattern[j] == b'*' {
            star = Some(j);
            j += 1;
            consumed = i;
        } else if let Some(pos) = star {
            consumed += 1;
            i = consumed;
            j = pos + 1;
        } else {
            return false;
        }
    }
    while pattern.get(j) == Some(&b'*') {
        j += 1;
    }
    j == pattern.len()
}
fn matches_filename(bytes: &[u8], pattern: &CString) -> bool {
    let pat = pattern.as_bytes();
    if pat == b"*.*" {
        return true;
    }
    // DOS-style "name.*" accepts an extensionless filename.
    glob(bytes, pat)
        || (!bytes.contains(&b'.') && pat.ends_with(b".*") && glob(bytes, &pat[..pat.len() - 2]))
}
fn raw_name(d: &Dta) -> &[u8] {
    d.name.split(|&b| b == 0).next().unwrap_or_default()
}
fn extension(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|&b| b == b'.')
        .map(|i| &name[i + 1..])
        .unwrap_or_default()
}
fn lexical(a: &[u8], b: &[u8]) -> Ordering {
    a.iter()
        .map(u8::to_ascii_uppercase)
        .cmp(b.iter().map(u8::to_ascii_uppercase))
        .then_with(|| a.cmp(b))
}
fn compare_dta(a: &Dta, b: &Dta, mode: u16, ids: Ids) -> Ordering {
    let rank = |d: &Dta| {
        if d.attrib & ids.parent != 0 {
            0
        } else if d.attrib & ids.dir != 0 {
            1
        } else {
            2
        }
    };
    let order = rank(a).cmp(&rank(b));
    if order != Ordering::Equal {
        return order;
    }
    let (an, bn) = (raw_name(a), raw_name(b));
    if rank(a) == 2 {
        let order = if mode == ids.sort[1] {
            lexical(extension(an), extension(bn))
        } else if mode == ids.sort[2] {
            b.length.cmp(&a.length)
        } else if mode == ids.sort[3] {
            (b.date, b.time).cmp(&(a.date, a.time))
        } else {
            Ordering::Equal
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    lexical(an, bn)
}
fn pattern(s: &str) -> R<CString> {
    if s.len() > 255 || !s.is_ascii() || s.contains('/') || s.contains('\\') || s.is_empty() {
        return Err("pattern must be 1..255 ASCII filename characters".into());
    }
    Ok(CString::new(s.to_ascii_uppercase())?)
}
// UTC Unix timestamp to DOS local-format calendar fields. This adapter uses UTC
// explicitly; dates outside the DOS range are clamped.
fn dos_date(st: SystemTime) -> (u16, u16) {
    let sec = st
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .clamp(315532800, 4354819199);
    let z = (sec / 86400) as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    let date = (((year.clamp(1980, 2107) - 1980) << 9) | (month << 5) | day) as u16;
    let h = sec / 3600 % 24;
    let m = sec / 60 % 60;
    let s = sec % 60;
    ((h << 11 | m << 5 | s / 2) as u16, date)
}
fn dta(bytes: &[u8], length: u64, dt: SystemTime, attrib: u16) -> R<Dta> {
    if bytes.len() > 255 || bytes.contains(&0) {
        return Err("name outside host DTA bounds".into());
    }
    let (time, date) = dos_date(dt);
    let mut name = [0u8; 256];
    name[..bytes.len()].copy_from_slice(bytes);
    Ok(Dta {
        name,
        length: length.min(u32::MAX as u64) as u32,
        time,
        date,
        attrib,
    })
}
struct List {
    path: PathBuf,
    entries: Vec<Dta>,
    paths: Vec<PathBuf>,
    ordered: Vec<u16>,
    truncated: bool,
    filter: CString,
    sort: usize,
    view: u16,
    view_ids: ViewIds,
    selected: Option<usize>,
    offset: usize,
    ids: Ids,
}
impl List {
    fn load(path: PathBuf, ids: Ids, view_ids: ViewIds, filter: CString) -> R<Self> {
        let mut l = Self {
            path: winfile_fs::directory(&path)?,
            entries: vec![],
            paths: vec![],
            ordered: vec![],
            truncated: false,
            filter,
            sort: 0,
            view: view_ids.all(),
            view_ids,
            selected: None,
            offset: 0,
            ids,
        };
        l.reload()?;
        Ok(l)
    }
    fn reload(&mut self) -> R<()> {
        let mut entries = Vec::new();
        let mut paths = Vec::new();
        let mut truncated = false;
        if let Some(p) = self.path.parent() {
            entries.push(dta(b"..", 0, UNIX_EPOCH, self.ids.dir | self.ids.parent)?);
            paths.push(p.to_path_buf());
        }
        for (scanned, e) in fs::read_dir(&self.path)?.enumerate() {
            if scanned >= MAX_ENTRIES || entries.len() == MAX_ENTRIES {
                truncated = true;
                break;
            }
            let Ok(e) = e else { continue };
            let n = name_bytes(&e.file_name());
            let Ok(mt) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            let dir = mt.file_type().is_dir()
                || (mt.file_type().is_symlink()
                    && fs::metadata(e.path()).is_ok_and(|m| m.is_dir()));
            if !dir && !matches_filename(&n, &self.filter) {
                continue;
            }
            let mut attr = if dir { self.ids.dir } else { 0 };
            if mt.permissions().readonly() {
                attr |= self.view_ids.readonly;
            }
            if n.first() == Some(&b'.') {
                attr |= self.view_ids.hidden;
            }
            entries.push(dta(
                &n,
                mt.len(),
                mt.modified().unwrap_or(UNIX_EPOCH),
                attr,
            )?);
            paths.push(e.path());
        }
        self.entries = entries;
        self.paths = paths;
        self.truncated = truncated;
        self.resort();
        Ok(())
    }
    fn resort(&mut self) {
        self.ordered = (0..self.entries.len() as u16).collect();
        let entries = &self.entries;
        let ids = self.ids;
        let id = self.ids.sort[self.sort];
        self.ordered.sort_by(|a, b| {
            if a == b {
                return Ordering::Equal;
            }
            // Parent first, directories before files, followed by the selected sort.
            compare_dta(&entries[*a as usize], &entries[*b as usize], id, ids)
        });
        self.selected = None;
        self.offset = 0;
    }
    fn open_path(&mut self, path: PathBuf) -> R<()> {
        let old = self.path.clone();
        self.path = winfile_fs::directory(&path)?;
        if let Err(e) = self.reload() {
            self.path = old;
            return Err(e);
        }
        println!("WINFILE_OPEN {}", self.path.display());
        Ok(())
    }
    fn open_selected(&mut self) -> R<()> {
        if let Some(i) = self.selected.and_then(|p| self.ordered.get(p)) {
            if self.entries[*i as usize].attrib & self.ids.dir != 0 {
                self.open_path(self.paths[*i as usize].clone())?;
            }
        }
        Ok(())
    }
    fn selected_entry(&self) -> Option<(&Path, &Dta)> {
        let i = usize::from(*self.ordered.get(self.selected?)?);
        Some((&self.paths[i], &self.entries[i]))
    }
    fn selected_object(&self) -> R<Object> {
        let (p, d) = self
            .selected_entry()
            .ok_or("select a file or directory first")?;
        if d.attrib & self.ids.parent != 0 {
            return Err("parent row is not a file operation target".into());
        }
        Object::capture(p.to_path_buf())
    }
    fn item(&self, i: usize) -> &Dta {
        &self.entries[self.ordered[i] as usize]
    }
    fn name(&self, i: usize) -> String {
        String::from_utf8_lossy(self.item(i).name.split(|&x| x == 0).next().unwrap()).to_string()
    }
    fn command(&mut self, cmd: u16) -> R<bool> {
        if cmd == self.ids.exit {
            return Ok(false);
        }
        if let Some(i) = self.ids.by.iter().position(|&v| v == cmd) {
            self.sort = i;
            self.resort();
            println!("WINFILE_SORT {}", self.ids.sort[i]);
        } else if cmd == self.ids.open {
            self.open_selected()?;
        } else if cmd == self.ids.refresh {
            self.reload()?;
        } else if cmd == self.ids.details {
            self.view = self.view_ids.all_details(self.view);
        } else if cmd == self.ids.name {
            self.view = self.view_ids.names_only(self.view);
        } else {
            println!("WINFILE_UNPORTED_COMMAND {cmd}");
        }
        Ok(true)
    }
}

fn original_menu(source: &Path) -> R<Menu> {
    let text = fs::read_to_string(source.join("messages/usa/WINFILE.RC"))?;
    if text.len() > 1_000_000 {
        return Err("resource bound exceeded".into());
    }
    // The archived frame menu has a literal #if 0 alternative; don't load
    // both branches. Other preprocessor directives in the menu fail closed.
    let mut found = false;
    let mut active = true;
    let mut conditional = false;
    let mut clean = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !found {
            if trimmed.split_whitespace().next() == Some("FRAMEMENU") {
                found = true;
            } else {
                continue;
            }
        }
        if trimmed.starts_with("STRINGTABLE") {
            break;
        }
        match trimmed {
            "#if 0" if !conditional => {
                conditional = true;
                active = false;
            }
            "#else" if conditional => {
                active = true;
            }
            "#endif" if conditional => {
                conditional = false;
                active = true;
            }
            _ if trimmed.starts_with('#') => {
                return Err("unsupported menu preprocessor directive".into())
            }
            _ if active => {
                clean.push_str(line);
                clean.push('\n');
            }
            _ => {}
        }
    }
    if !found || conditional {
        return Err("frame menu missing or conditional unfinished".into());
    }
    Ok(parse_menu(&clean, "FRAMEMENU")?)
}

struct Ui {
    c: RustConnection,
    w: u32,
    gc: u32,
    wm_protocols: u32,
    wm_delete: u32,
    width: u16,
    height: u16,
    bg: u32,
    white: u32,
    ink: u32,
    selected: u32,
}
impl Ui {
    fn new() -> R<Self> {
        Self::new_for("File Manager - native Linux port", None, None)
    }
    fn new_for(title: &str, size: Option<(u16, u16)>, parent: Option<u32>) -> R<Self> {
        let (c, screen) = x11rb::connect(None)?;
        let s = &c.setup().roots[screen];
        let (root, visual, colormap, ink, white) = (
            s.root,
            s.root_visual,
            s.default_colormap,
            s.black_pixel,
            s.white_pixel,
        );
        let bg = c
            .alloc_color(colormap, 0xc000, 0xc000, 0xc000)?
            .reply()?
            .pixel;
        let selected = c.alloc_color(colormap, 0, 0, 0x8000)?.reply()?.pixel;
        let width = size
            .map(|s| s.0)
            .unwrap_or(s.width_in_pixels.min(800).max(300));
        let height = size
            .map(|s| s.1)
            .unwrap_or(s.height_in_pixels.min(600).max(200));
        let w = c.generate_id()?;
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            w,
            root,
            0,
            0,
            width,
            height,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new().background_pixel(bg).event_mask(
                EventMask::EXPOSURE
                    | EventMask::STRUCTURE_NOTIFY
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS,
            ),
        )?
        .check()?;
        let wm_protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wm_delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        c.change_property32(
            PropMode::REPLACE,
            w,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        )?
        .check()?;
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        )?
        .check()?;
        let font = c.generate_id()?;
        c.open_font(font, b"fixed")?.check()?;
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            w,
            &CreateGCAux::new().font(font).foreground(ink).background(bg),
        )?
        .check()?;
        c.close_font(font)?.check()?;
        if let Some(parent) = parent {
            c.change_property32(
                PropMode::REPLACE,
                w,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                &[parent],
            )?
            .check()?;
            let state = c.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
            let modal = c.intern_atom(false, b"_NET_WM_STATE_MODAL")?.reply()?.atom;
            c.change_property32(PropMode::REPLACE, w, state, AtomEnum::ATOM, &[modal])?
                .check()?;
        }
        if size.is_some() {
            viewport::hints(&c, w, (width, height), Some((width, height)))?;
        } else {
            viewport::hints(&c, w, (320, 220), None)?;
        }
        c.map_window(w)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            w,
            gc,
            wm_protocols,
            wm_delete,
            width,
            height,
            bg,
            white,
            ink,
            selected,
        })
    }
    fn fill(&self, r: Rect, pixel: u32) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.w,
                    height: r.h,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, pixel: u32) -> R<()> {
        if x < 0 || y < 0 || x as u16 >= self.width || y as u16 >= self.height {
            return Ok(());
        }
        let bytes = s
            .chars()
            .map(|c| {
                if matches!(c, ' '..='~') {
                    c as u8
                } else {
                    b'?'
                }
            })
            .take(self.width.saturating_sub(x as u16) as usize / 6)
            .collect::<Vec<_>>();
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        for (i, chunk) in bytes.chunks(250).enumerate() {
            let mut data = vec![chunk.len() as u8, 0];
            data.extend_from_slice(chunk);
            self.c
                .poly_text8(self.w, self.gc, x + (i * 250 * 6) as i16, y, &data)?
                .check()?;
        }
        Ok(())
    }
    fn visible_lines(&self) -> usize {
        self.height.saturating_sub(90) as usize / ROW_HEIGHT as usize
    }
    fn tree_width(&self, panes: Panes) -> u16 {
        match panes {
            Panes::Both => (self.width / 3).min(220 + self.width.saturating_sub(800) / 4),
            Panes::Tree => self.width.saturating_sub(8),
            Panes::Directory => 0,
        }
    }
    fn clipped_text(&self, x: i16, y: i16, s: &str, pixel: u32, max_px: u16) -> R<()> {
        let show = s.chars().take(max_px as usize / 6).collect::<String>();
        self.text(x, y, &show, pixel)
    }
    fn draw(
        &self,
        menu: &State,
        list: &List,
        tree: &Tree,
        panes: Panes,
        controls: &Controls,
    ) -> R<()> {
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.width,
                h: self.height,
            },
            self.bg,
        )?;
        let start = BAR_H as i16 + 20;
        self.draw_pathbar(list, controls)?;
        self.fill(
            Rect {
                x: 4,
                y: start,
                w: self.width.saturating_sub(8),
                h: self.height.saturating_sub(start as u16 + 24),
            },
            self.white,
        )?;
        let tree_w = self.tree_width(panes);
        if panes != Panes::Directory {
            self.text(10, start + 14, "Directory tree", self.ink)?;
            if panes == Panes::Both {
                self.fill(
                    Rect {
                        x: tree_w as i16 + 4,
                        y: start,
                        w: 2,
                        h: self.height.saturating_sub(start as u16 + 24),
                    },
                    self.ink,
                )?;
            }
            for row in 0..self.visible_lines() {
                let Some(&idx) = tree.visible.get(tree.offset + row) else {
                    break;
                };
                let Some((depth, expanded, maybe, label)) = tree.row(idx) else {
                    continue;
                };
                let y = start + ROW_HEIGHT * (row as i16 + 1);
                let x = 10 + 14 * i16::from(depth);
                if x >= tree_w as i16 {
                    continue;
                }
                let active = tree.selected == idx;
                if active {
                    self.fill(
                        Rect {
                            x: 4,
                            y,
                            w: tree_w,
                            h: ROW_HEIGHT as u16,
                        },
                        self.selected,
                    )?;
                }
                let color = if active { self.white } else { self.ink };
                let marker = if maybe {
                    if expanded {
                        "-"
                    } else {
                        "+"
                    }
                } else {
                    " "
                };
                self.clipped_text(
                    x,
                    y + 14,
                    &format!("{marker} {label}"),
                    color,
                    tree_w.saturating_sub(x as u16),
                )?;
            }
        }
        if panes != Panes::Tree {
            let x = 10 + tree_w as i16;
            let available = self.width.saturating_sub(x as u16 + 4);
            let chars = available as usize / 6;
            self.clipped_text(
                x,
                start + 14,
                &list.view_ids.format_header(list.view, chars),
                self.ink,
                available,
            )?;
            for row in 0..self.visible_lines() {
                let idx = list.offset + row;
                if idx >= list.ordered.len() {
                    break;
                }
                let d = list.item(idx);
                let y = start + ROW_HEIGHT * (row as i16 + 1);
                let active = list.selected == Some(idx);
                if active {
                    self.fill(
                        Rect {
                            x: x - 6,
                            y,
                            w: available + 6,
                            h: ROW_HEIGHT as u16,
                        },
                        self.selected,
                    )?;
                }
                let color = if active { self.white } else { self.ink };
                let row = list
                    .view_ids
                    .format_row(list.view, &list.name(idx), d, chars);
                self.clipped_text(x, y + 14, &row, color, available)?;
            }
        }
        let footer = format!(
            "{} objects{} | filter: {} | {}",
            list.ordered.len(),
            if list.truncated || tree.limited {
                " (limited)"
            } else {
                ""
            },
            list.filter.to_string_lossy(),
            controls.status
        );
        self.clipped_text(
            8,
            self.height.saturating_sub(6) as i16,
            &footer,
            self.ink,
            self.width.saturating_sub(16),
        )?;
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.width,
                h: BAR_H,
            },
            self.bg,
        )?;
        for r in menu.bars() {
            self.text(r.area.x + 8, 17, &r.label, self.ink)?;
        }
        for panel in menu.panels() {
            for r in panel {
                self.fill(r.area, self.bg)?;
                if r.separator {
                    self.fill(
                        Rect {
                            x: r.area.x + 4,
                            y: r.area.y + 3,
                            w: r.area.w.saturating_sub(8),
                            h: 1,
                        },
                        self.ink,
                    )?;
                } else {
                    self.text(
                        r.area.x + 7,
                        r.area.y + 17,
                        &r.label,
                        if r.enabled { self.ink } else { self.white },
                    )?;
                }
            }
        }
        self.draw_overlay(controls)?;
        self.c.flush()?;
        Ok(())
    }
}
fn keysyms(ui: &Ui, key: u8) -> R<Vec<u32>> {
    Ok(ui.c.get_keyboard_mapping(key, 1)?.reply()?.keysyms)
}

#[derive(Default)]
struct Controls {
    path: Option<Editor>,
    modal: Option<Modal>,
    status: String,
}
struct Editor {
    text: String,
    cursor: usize,
    all: bool,
}
impl Editor {
    fn new(text: String) -> Self {
        let cursor = text.chars().count();
        Self {
            text,
            cursor,
            all: true,
        }
    }
    fn key(&mut self, k: u32, ctrl: bool) {
        let mut chars = self.text.chars().collect::<Vec<_>>();
        let n = chars.len();
        if ctrl && matches!(k, 0x61 | 0x41) {
            self.all = true;
            self.cursor = n;
            return;
        }
        match k {
            0xff50 => {
                self.cursor = 0;
                self.all = false;
            }
            0xff57 => {
                self.cursor = n;
                self.all = false;
            }
            0xff51 => {
                self.cursor = self.cursor.saturating_sub(1);
                self.all = false;
            }
            0xff53 => {
                self.cursor = (self.cursor + 1).min(n);
                self.all = false;
            }
            0xff08 | 0xffff => {
                if self.all {
                    chars.clear();
                    self.cursor = 0;
                } else if k == 0xff08 && self.cursor > 0 {
                    self.cursor -= 1;
                    chars.remove(self.cursor);
                } else if k == 0xffff && self.cursor < n {
                    chars.remove(self.cursor);
                }
                self.all = false;
            }
            _ if !ctrl => {
                let code = if k & 0xff000000 == 0x01000000 {
                    k & 0x00ffffff
                } else {
                    k
                };
                if let Some(c) = char::from_u32(code)
                    .filter(|c| !c.is_control() && (code < 0x100 || k & 0xff000000 == 0x01000000))
                {
                    if self.all {
                        chars.clear();
                        self.cursor = 0;
                    }
                    if chars.len() < 4096 {
                        chars.insert(self.cursor, c);
                        self.cursor += 1;
                    }
                    self.all = false;
                }
            }
            _ => {}
        }
        self.text = chars.into_iter().collect();
    }
}
enum Prompt {
    Mkdir,
    Transfer(Operation, Object),
}
enum Modal {
    Input {
        title: String,
        prompt: Prompt,
        editor: Editor,
    },
    Confirm(Plan),
    Preview {
        title: String,
        lines: Vec<String>,
        offset: usize,
    },
}
impl Controls {
    fn ok(&mut self, s: impl Into<String>) {
        self.status = s.into();
        println!("WINFILE_STATUS {}", self.status);
    }
    fn error(&mut self, e: impl std::fmt::Display) {
        self.status = format!("Error: {e}");
        eprintln!("WINFILE_ERROR {e}");
    }
}
fn inner(r: Rect) -> Rect {
    Rect {
        x: r.x + 1,
        y: r.y + 1,
        w: r.w.saturating_sub(2),
        h: r.h.saturating_sub(2),
    }
}
impl Ui {
    fn box_fill(&self, r: Rect, fill: u32) -> R<()> {
        self.fill(r, self.ink)?;
        self.fill(inner(r), fill)
    }
    fn button(&self, r: Rect, title: &str) -> R<()> {
        self.box_fill(r, self.bg)?;
        self.text(
            r.x + ((r.w as i16 - title.len() as i16 * 6) / 2).max(2),
            r.y + r.h as i16 / 2 + 4,
            title,
            self.ink,
        )
    }
    fn path_rects(&self) -> [Rect; 4] {
        let w = self.width;
        let field = w.saturating_sub(127);
        [
            Rect {
                x: 4,
                y: BAR_H as i16 + 2,
                w: field,
                h: 17,
            },
            Rect {
                x: w as i16 - 118,
                y: BAR_H as i16 + 2,
                w: 34,
                h: 17,
            },
            Rect {
                x: w as i16 - 81,
                y: BAR_H as i16 + 2,
                w: 36,
                h: 17,
            },
            Rect {
                x: w as i16 - 42,
                y: BAR_H as i16 + 2,
                w: 38,
                h: 17,
            },
        ]
    }
    fn draw_editor(&self, r: Rect, ed: &Editor) -> R<()> {
        self.box_fill(r, self.white)?;
        let avail = (r.w.saturating_sub(8) / 6) as usize;
        let start = ed.cursor.saturating_sub(avail.saturating_sub(1));
        let text = ed.text.chars().skip(start).take(avail).collect::<String>();
        let x = r.x + 4;
        let y = r.y + 12;
        if ed.all {
            self.fill(
                Rect {
                    x,
                    y: r.y + 2,
                    w: (text.chars().count() * 6) as u16,
                    h: r.h.saturating_sub(4),
                },
                self.selected,
            )?;
            self.text(x, y, &text, self.white)?;
        } else {
            self.text(x, y, &text, self.ink)?;
            self.fill(
                Rect {
                    x: x + 6 * ed.cursor.saturating_sub(start) as i16,
                    y: r.y + 3,
                    w: 1,
                    h: r.h.saturating_sub(6),
                },
                self.ink,
            )?;
        }
        Ok(())
    }
    fn draw_pathbar(&self, list: &List, controls: &Controls) -> R<()> {
        let [path, up, root, home] = self.path_rects();
        if let Some(ed) = &controls.path {
            self.draw_editor(path, ed)?;
        } else {
            self.box_fill(path, self.white)?;
            self.clipped_text(
                path.x + 4,
                path.y + 12,
                &list.path.to_string_lossy(),
                self.ink,
                path.w.saturating_sub(8),
            )?;
        }
        self.button(up, "Up")?;
        self.button(root, "Root")?;
        self.button(home, "Home")
    }
    fn modal_rect(&self, preview: bool) -> Rect {
        let w = self.width.saturating_sub(20).min(550);
        let h = if preview {
            self.height.saturating_sub(36)
        } else {
            174.min(self.height.saturating_sub(20))
        };
        Rect {
            x: ((self.width - w) / 2) as i16,
            y: ((self.height - h) / 2) as i16,
            w,
            h,
        }
    }
    fn modal_buttons(&self, r: Rect) -> (Rect, Rect) {
        (
            Rect {
                x: r.x + r.w as i16 - 156,
                y: r.y + r.h as i16 - 30,
                w: 70,
                h: 22,
            },
            Rect {
                x: r.x + r.w as i16 - 80,
                y: r.y + r.h as i16 - 30,
                w: 70,
                h: 22,
            },
        )
    }
    fn draw_overlay(&self, c: &Controls) -> R<()> {
        let Some(m) = &c.modal else { return Ok(()) };
        let preview = matches!(m, Modal::Preview { .. });
        let r = self.modal_rect(preview);
        self.box_fill(r, self.bg)?;
        self.fill(
            Rect {
                x: r.x + 2,
                y: r.y + 2,
                w: r.w.saturating_sub(4),
                h: 19,
            },
            self.selected,
        )?;
        let title = match m {
            Modal::Input { title, .. } | Modal::Preview { title, .. } => title.as_str(),
            Modal::Confirm(_) => "Confirm File Operation",
        };
        self.clipped_text(r.x + 6, r.y + 15, title, self.white, r.w.saturating_sub(12))?;
        let (ok, cancel) = self.modal_buttons(r);
        match m {
            Modal::Input { prompt, editor, .. } => {
                let message = match prompt {
                    Prompt::Mkdir => "Create directory:".to_string(),
                    Prompt::Transfer(op, o) => format!("{op:?}: {}", o.path.display()),
                };
                for (i, line) in wrap_text(&message, (r.w.saturating_sub(20) / 6) as usize)
                    .into_iter()
                    .take(3)
                    .enumerate()
                {
                    self.text(r.x + 10, r.y + 36 + 14 * i as i16, &line, self.ink)?;
                }
                self.draw_editor(
                    Rect {
                        x: r.x + 10,
                        y: r.y + 85,
                        w: r.w.saturating_sub(20),
                        h: 24,
                    },
                    editor,
                )?;
                self.button(ok, "OK")?;
                self.button(cancel, "Cancel")?;
            }
            Modal::Confirm(plan) => {
                for (i, line) in wrap_text(&plan.summary(), (r.w.saturating_sub(20) / 6) as usize)
                    .into_iter()
                    .take(7)
                    .enumerate()
                {
                    self.text(r.x + 10, r.y + 36 + 14 * i as i16, &line, self.ink)?;
                }
                self.button(ok, "Yes")?;
                self.button(cancel, "Cancel")?;
            }
            Modal::Preview { lines, offset, .. } => {
                let area = Rect {
                    x: r.x + 8,
                    y: r.y + 26,
                    w: r.w.saturating_sub(16),
                    h: r.h.saturating_sub(64),
                };
                self.box_fill(area, self.white)?;
                let rows = (area.h.saturating_sub(6) / 14) as usize;
                for (i, line) in lines.iter().skip(*offset).take(rows).enumerate() {
                    self.clipped_text(
                        area.x + 4,
                        area.y + 13 + i as i16 * 14,
                        line,
                        self.ink,
                        area.w.saturating_sub(8),
                    )?;
                }
                self.button(cancel, "Close")?;
            }
        }
        Ok(())
    }
}
fn wrap_text(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let chars = s.chars().collect::<Vec<_>>();
    chars.chunks(width).map(|x| x.iter().collect()).collect()
}
fn navigate(list: &mut List, tree: &mut Tree, c: &mut Controls, p: PathBuf) {
    match list.open_path(p) {
        Ok(()) => {
            if let Err(e) = tree.sync(&list.path) {
                c.error(e);
            } else {
                c.status.clear();
            }
        }
        Err(e) => c.error(e),
    }
    c.path = None;
}
fn navigate_input(list: &mut List, tree: &mut Tree, c: &mut Controls, text: &str) {
    match winfile_fs::input_path(&list.path, text) {
        Ok(p) => navigate(list, tree, c, p),
        Err(e) => c.error(e),
    }
}
fn open_selection(list: &mut List, tree: &mut Tree, c: &mut Controls, properties: bool) {
    if let Some((path, data)) = list.selected_entry() {
        let p = path.to_path_buf();
        let dir = data.attrib & list.ids.dir != 0;
        if dir && !properties {
            navigate(list, tree, c, p);
        } else {
            let result = if properties {
                fs::symlink_metadata(&p)
                    .map(|m| {
                        vec![
                            format!("Path: {}", p.display()),
                            format!("Size: {} bytes", m.len()),
                            format!("Directory: {}", m.is_dir()),
                            format!("Symbolic link: {}", m.file_type().is_symlink()),
                            format!("Read only: {}", m.permissions().readonly()),
                        ]
                    })
                    .map_err(Into::into)
            } else {
                winfile_fs::preview(&p)
            };
            match result {
                Ok(lines) => {
                    println!("WINFILE_PREVIEW {}", p.display());
                    c.modal = Some(Modal::Preview {
                        title: p
                            .file_name()
                            .unwrap_or(p.as_os_str())
                            .to_string_lossy()
                            .into_owned(),
                        lines,
                        offset: 0,
                    });
                }
                Err(e) => c.error(e),
            }
        }
    } else {
        c.error("select a file or directory first");
    }
}
fn begin_operation(list: &List, c: &mut Controls, op: Operation) {
    match list.selected_object() {
        Ok(o) => {
            if op == Operation::Delete {
                c.modal = Some(Modal::Confirm(Plan::delete(o)));
                return;
            }
            let (title, initial) = match op {
                Operation::Copy => ("Copy File(s)", String::new()),
                Operation::Move => ("Move File(s)", String::new()),
                Operation::Rename => (
                    "Rename File",
                    o.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
                _ => unreachable!(),
            };
            c.modal = Some(Modal::Input {
                title: title.into(),
                prompt: Prompt::Transfer(op, o),
                editor: Editor::new(initial),
            });
        }
        Err(e) => c.error(e),
    }
}
fn begin_mkdir(c: &mut Controls) {
    c.modal = Some(Modal::Input {
        title: "Create Directory".into(),
        prompt: Prompt::Mkdir,
        editor: Editor::new(String::new()),
    });
}
fn after_change(list: &mut List, tree: &mut Tree, c: &mut Controls, msg: String) {
    println!("WINFILE_FS_OK {msg}");
    if let Err(e) = list.reload() {
        c.error(e);
        return;
    }
    match Tree::new(&list.path) {
        Ok(t) => *tree = t,
        Err(e) => {
            c.error(e);
            return;
        }
    }
    c.ok(msg);
}
fn execute_plan(list: &mut List, tree: &mut Tree, c: &mut Controls, plan: Plan, confirmed: bool) {
    match plan.execute(confirmed) {
        Ok(msg) => after_change(list, tree, c, msg),
        Err(e) => c.error(e),
    }
}
fn apply_modal(list: &mut List, tree: &mut Tree, c: &mut Controls, m: Modal) {
    match m {
        Modal::Input { prompt, editor, .. } => match prompt {
            Prompt::Mkdir => match winfile_fs::mkdir(&list.path, &editor.text) {
                Ok(p) => after_change(list, tree, c, format!("Created {}", p.display())),
                Err(e) => c.error(e),
            },
            Prompt::Transfer(op, src) => match Plan::destination(op, src, &list.path, &editor.text)
            {
                Ok(plan) if plan.needs_confirmation() => c.modal = Some(Modal::Confirm(plan)),
                Ok(plan) => execute_plan(list, tree, c, plan, false),
                Err(e) => c.error(e),
            },
        },
        Modal::Confirm(plan) => execute_plan(list, tree, c, plan, true),
        Modal::Preview { .. } => {}
    }
}
fn handle_modal_key(list: &mut List, tree: &mut Tree, c: &mut Controls, k: u32, ctrl: bool) {
    let Some(mut m) = c.modal.take() else {
        return;
    };
    if k == 0xff1b {
        c.status = "Cancelled".into();
        return;
    }
    match &mut m {
        Modal::Input { editor, .. } if k != 0xff0d => {
            editor.key(k, ctrl);
            c.modal = Some(m);
        }
        Modal::Input { .. } => apply_modal(list, tree, c, m),
        Modal::Confirm(_) if matches!(k, 0x79 | 0x59) => apply_modal(list, tree, c, m),
        Modal::Confirm(_) if matches!(k, 0xff0d | 0x6e | 0x4e) => c.status = "Cancelled".into(),
        Modal::Confirm(_) => c.modal = Some(m),
        Modal::Preview { offset, lines, .. } => {
            if k == 0xff0d {
                return;
            }
            match k {
                0xff52 => *offset = offset.saturating_sub(1),
                0xff54 => *offset = (*offset + 1).min(lines.len().saturating_sub(1)),
                0xff55 => *offset = offset.saturating_sub(20),
                0xff56 => *offset = (*offset + 20).min(lines.len().saturating_sub(1)),
                _ => {}
            }
            c.modal = Some(m);
        }
    }
}
fn handle_modal_click(
    ui: &Ui,
    list: &mut List,
    tree: &mut Tree,
    c: &mut Controls,
    e: &ButtonPressEvent,
) {
    let Some(mut m) = c.modal.take() else {
        return;
    };
    let r = ui.modal_rect(matches!(m, Modal::Preview { .. }));
    let (ok, cancel) = ui.modal_buttons(r);
    if e.detail == 1 && cancel.contains(e.event_x, e.event_y) {
        c.status = "Cancelled".into();
        return;
    }
    if e.detail == 1 && ok.contains(e.event_x, e.event_y) && !matches!(m, Modal::Preview { .. }) {
        apply_modal(list, tree, c, m);
        return;
    }
    if let Modal::Preview { offset, lines, .. } = &mut m {
        if e.detail == 4 {
            *offset = offset.saturating_sub(3);
        } else if e.detail == 5 {
            *offset = (*offset + 3).min(lines.len().saturating_sub(1));
        }
    }
    c.modal = Some(m);
}
fn actual_key(ui: &Ui, e: &KeyPressEvent) -> R<u32> {
    let k = keysyms(ui, e.detail)?;
    let i = usize::from(e.state.contains(KeyButMask::SHIFT));
    Ok(*k
        .get(i)
        .filter(|&&x| x != 0)
        .or_else(|| k.first())
        .unwrap_or(&0))
}

fn gui(source: &Path, mut list: List, smoke: bool) -> R<()> {
    let mut menu = State::new(original_menu(source)?);
    let wm = Defines::read(source.join("WINFILE.H"))?;
    let mut ui = Ui::new()?;
    let mut tree = Tree::new(&list.path)?;
    let mut panes = Panes::Both;
    let mut controls = Controls::default();
    println!("WINFILE_OPEN {}", list.path.display());
    ui.draw(&menu, &list, &tree, panes, &controls)?;
    if smoke {
        let g = ui.c.get_geometry(ui.w)?.reply()?;
        if g.width != ui.width || g.height != ui.height {
            return Err("geometry mismatch".into());
        }
        println!(
            "WINFILE_X11_SMOKE_OK objects={} menus={}",
            list.entries.len(),
            menu.bars().len()
        );
        ui.c.destroy_window(ui.w)?.check()?;
        return Ok(());
    }
    let mut last_click: Option<(PathBuf, u32)> = None;
    loop {
        match ui.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => {}
            Event::ConfigureNotify(e) if e.window == ui.w => {
                ui.width = e.width;
                ui.height = e.height;
                let count = ui.visible_lines().max(1);
                list.offset = list.offset.min(list.ordered.len().saturating_sub(count));
                tree.offset = tree.offset.min(tree.visible.len().saturating_sub(count));
                if let Some(idx) = list.selected {
                    if idx < list.offset {
                        list.offset = idx;
                    } else if idx >= list.offset + count {
                        list.offset = idx + 1 - count;
                    }
                }
                if let Some(Modal::Preview { lines, offset, .. }) = &mut controls.modal {
                    let r = ui.modal_rect(true);
                    let count = (r.h.saturating_sub(70) / 14).max(1) as usize;
                    *offset = (*offset).min(lines.len().saturating_sub(count));
                }
                last_click = None;
            }
            Event::ClientMessage(e)
                if e.type_ == ui.wm_protocols && e.data.as_data32()[0] == ui.wm_delete =>
            {
                break
            }
            Event::DestroyNotify(e) if e.window == ui.w => break,
            Event::ButtonPress(e) if controls.modal.is_some() => {
                handle_modal_click(&ui, &mut list, &mut tree, &mut controls, &e);
                last_click = None;
            }
            Event::ButtonPress(e) => {
                let tree_area = panes != Panes::Directory
                    && (panes == Panes::Tree || e.event_x < ui.tree_width(panes) as i16 + 4);
                if e.detail == 4 || e.detail == 5 {
                    let (offset, count) = if tree_area {
                        (&mut tree.offset, tree.visible.len())
                    } else {
                        (&mut list.offset, list.ordered.len())
                    };
                    if e.detail == 4 {
                        *offset = offset.saturating_sub(3)
                    } else {
                        *offset = (*offset + 3).min(count.saturating_sub(ui.visible_lines()))
                    }
                    last_click = None;
                } else if e.detail == 1 {
                    let rects = ui.path_rects();
                    if !menu.is_open() && rects[0].contains(e.event_x, e.event_y) {
                        controls.path = Some(Editor::new(list.path.to_string_lossy().into_owned()));
                        last_click = None;
                    } else if !menu.is_open() && rects[1].contains(e.event_x, e.event_y) {
                        if let Some(p) = list.path.parent().map(Path::to_path_buf) {
                            navigate(&mut list, &mut tree, &mut controls, p);
                        }
                        last_click = None;
                    } else if !menu.is_open() && rects[2].contains(e.event_x, e.event_y) {
                        navigate(&mut list, &mut tree, &mut controls, PathBuf::from("/"));
                        last_click = None;
                    } else if !menu.is_open() && rects[3].contains(e.event_x, e.event_y) {
                        match winfile_fs::home() {
                            Ok(p) => navigate(&mut list, &mut tree, &mut controls, p),
                            Err(e) => controls.error(e),
                        }
                        last_click = None;
                    } else {
                        controls.path = None;
                        let was_open = menu.is_open();
                        match menu.click(e.event_x, e.event_y) {
                            Action::Command(cmd) => {
                                match cmd.as_str() {
                                    "IDM_OPEN" => {
                                        open_selection(&mut list, &mut tree, &mut controls, false)
                                    }
                                    "IDM_ATTRIBS" => {
                                        open_selection(&mut list, &mut tree, &mut controls, true)
                                    }
                                    "IDM_COPY" => {
                                        begin_operation(&list, &mut controls, Operation::Copy)
                                    }
                                    "IDM_MOVE" => {
                                        begin_operation(&list, &mut controls, Operation::Move)
                                    }
                                    "IDM_RENAME" => {
                                        begin_operation(&list, &mut controls, Operation::Rename)
                                    }
                                    "IDM_DELETE" => {
                                        begin_operation(&list, &mut controls, Operation::Delete)
                                    }
                                    "IDM_MAKEDIR" => begin_mkdir(&mut controls),
                                    "IDM_RUN" => controls.error(
                                        "program execution is not available in File Manager",
                                    ),
                                    "IDM_VOTHER" => {
                                        match winfile_details::show(
                                            source,
                                            ui.w,
                                            list.view_ids,
                                            list.view,
                                        ) {
                                            Ok(v) => {
                                                list.view = v;
                                                let chars = ui
                                                    .width
                                                    .saturating_sub(ui.tree_width(panes) + 14)
                                                    as usize
                                                    / 6;
                                                println!(
                                                    "WINFILE_COLUMNS {}",
                                                    list.view_ids.format_header(list.view, chars)
                                                );
                                            }
                                            Err(e) => controls.error(e),
                                        }
                                    }
                                    "IDM_BOTH" | "IDM_TREEONLY" | "IDM_DIRONLY" => {
                                        panes = match cmd.as_str() {
                                            "IDM_BOTH" => Panes::Both,
                                            "IDM_TREEONLY" => Panes::Tree,
                                            _ => Panes::Directory,
                                        };
                                        println!("WINFILE_PANES {cmd}");
                                    }
                                    "IDM_EXPONE" => {
                                        if let Err(e) = tree.expand(tree.selected) {
                                            controls.error(e);
                                        }
                                    }
                                    "IDM_COLLAPSE" => tree.collapse(tree.selected),
                                    _ => {
                                        if let Some(id) = wm.resolve(&cmd) {
                                            match list.command(id) {
                                                Ok(false) => break,
                                                Ok(true) => {
                                                    if let Err(e) = tree.sync(&list.path) {
                                                        controls.error(e);
                                                    }
                                                }
                                                Err(e) => controls.error(e),
                                            }
                                        }
                                    }
                                }
                                last_click = None;
                            }
                            Action::None if !was_open => {
                                let y = e.event_y - (BAR_H as i16 + 20 + ROW_HEIGHT);
                                if y >= 0
                                    && ((y / ROW_HEIGHT) as usize) < ui.visible_lines()
                                    && e.event_y < (ui.height.saturating_sub(24)) as i16
                                {
                                    if tree_area {
                                        let idx = tree.offset + (y / ROW_HEIGHT) as usize;
                                        if let Some(&i) = tree.visible.get(idx) {
                                            let (depth, _, maybe, _) = tree.row(i).unwrap();
                                            let marker = 10 + 14 * i16::from(depth);
                                            if maybe
                                                && e.event_x >= marker
                                                && e.event_x < marker + 12
                                            {
                                                let previous = tree.selected;
                                                if let Err(err) = tree.toggle(i) {
                                                    controls.error(err);
                                                } else if previous != tree.selected {
                                                    if let Some(path) = tree
                                                        .path(tree.selected)
                                                        .map(Path::to_path_buf)
                                                    {
                                                        navigate(
                                                            &mut list,
                                                            &mut tree,
                                                            &mut controls,
                                                            path,
                                                        );
                                                    }
                                                }
                                            } else if let Some(path) =
                                                tree.path(i).map(Path::to_path_buf)
                                            {
                                                navigate(
                                                    &mut list,
                                                    &mut tree,
                                                    &mut controls,
                                                    path.clone(),
                                                );
                                                if list.path == path {
                                                    println!(
                                                        "WINFILE_TREE_OPEN {}",
                                                        list.path.display()
                                                    );
                                                }
                                            }
                                        }
                                        last_click = None;
                                    } else if panes != Panes::Tree {
                                        let idx = list.offset + (y / ROW_HEIGHT) as usize;
                                        if idx < list.ordered.len() {
                                            list.selected = Some(idx);
                                            if let Some((path, _)) = list.selected_entry() {
                                                let p = path.to_path_buf();
                                                if last_click.as_ref().is_some_and(|(old, t)| {
                                                    old == &p && e.time.wrapping_sub(*t) < 450
                                                }) {
                                                    open_selection(
                                                        &mut list,
                                                        &mut tree,
                                                        &mut controls,
                                                        false,
                                                    );
                                                    last_click = None;
                                                } else {
                                                    last_click = Some((p, e.time));
                                                }
                                            }
                                        } else {
                                            list.selected = None;
                                            last_click = None;
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::KeyPress(e) => {
                let k = actual_key(&ui, &e)?;
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let alt = e.state.contains(KeyButMask::MOD1);
                let shift = e.state.contains(KeyButMask::SHIFT);
                last_click = None;
                if controls.modal.is_some() {
                    handle_modal_key(&mut list, &mut tree, &mut controls, k, ctrl);
                } else if let Some(mut editor) = controls.path.take() {
                    match k {
                        0xff1b => {}
                        0xff0d => navigate_input(&mut list, &mut tree, &mut controls, &editor.text),
                        _ => {
                            editor.key(k, ctrl);
                            controls.path = Some(editor);
                        }
                    }
                } else if ctrl && matches!(k, 0x6c | 0x4c) {
                    menu.close();
                    controls.path = Some(Editor::new(list.path.to_string_lossy().into_owned()));
                } else if (alt && k == 0xff52) || k == 0xff08 {
                    if let Some(p) = list.path.parent().map(Path::to_path_buf) {
                        navigate(&mut list, &mut tree, &mut controls, p);
                    }
                } else if alt && k == 0xff50 {
                    match winfile_fs::home() {
                        Ok(p) => navigate(&mut list, &mut tree, &mut controls, p),
                        Err(e) => controls.error(e),
                    }
                } else if ctrl && k == 0xff50 {
                    navigate(&mut list, &mut tree, &mut controls, PathBuf::from("/"));
                } else if ctrl && shift && matches!(k, 0x6e | 0x4e) {
                    begin_mkdir(&mut controls);
                } else if k == 0xff1b {
                    if menu.is_open() {
                        menu.close();
                    } else {
                        break;
                    }
                } else if k == 0xff0d {
                    open_selection(&mut list, &mut tree, &mut controls, alt);
                } else if k == 0xffc4 {
                    begin_operation(&list, &mut controls, Operation::Move);
                } else if k == 0xffc5 {
                    begin_operation(&list, &mut controls, Operation::Copy);
                } else if k == 0xffbf {
                    begin_operation(&list, &mut controls, Operation::Rename);
                } else if k == 0xffff {
                    begin_operation(&list, &mut controls, Operation::Delete);
                } else if k == 0xffc2 {
                    match list.reload() {
                        Ok(()) => match Tree::new(&list.path) {
                            Ok(t) => tree = t,
                            Err(e) => controls.error(e),
                        },
                        Err(e) => controls.error(e),
                    }
                } else if matches!(k, 0xff52 | 0xff54 | 0xff50 | 0xff57 | 0xff55 | 0xff56)
                    && !list.ordered.is_empty()
                {
                    let max = list.ordered.len() - 1;
                    let old = list.selected.unwrap_or(0);
                    let visible = ui.visible_lines().max(1);
                    let idx = match k {
                        0xff52 => old.saturating_sub(1),
                        0xff54 => (old + 1).min(max),
                        0xff50 => 0,
                        0xff57 => max,
                        0xff55 => old.saturating_sub(visible),
                        _ => (old + visible).min(max),
                    };
                    list.selected = Some(idx);
                    if idx < list.offset {
                        list.offset = idx;
                    } else if idx >= list.offset + visible {
                        list.offset = idx + 1 - visible;
                    }
                }
            }
            _ => continue,
        }
        ui.draw(&menu, &list, &tree, panes, &controls)?;
    }
    Ok(())
}

fn proof(ids: Ids) -> R<()> {
    for (name, pat, expected) in [
        ("README", "*.*", true),
        ("foo.txt", "*.TXT", true),
        ("FOO.COM", "*.TXT", false),
        ("A.TXT", "?.TXT", true),
        ("AB.TXT", "?.TXT", false),
    ] {
        if matches_filename(name.as_bytes(), &pattern(pat)?) != expected {
            return Err(format!("original wildcard result mismatch {name} {pat}").into());
        }
    }
    let t = UNIX_EPOCH + std::time::Duration::from_secs(315532800);
    let rows = [
        dta(b"z.bin", 200, t, 0)?,
        dta(b"Alpha.txt", 10, t, 0)?,
        dta(b"zzdir", 0, t, ids.dir)?,
        dta(b"..", 0, t, ids.dir | ids.parent)?,
        dta(b"a.bin", 50, t + std::time::Duration::from_secs(86400), 0)?,
    ];
    let expected = [
        [3, 2, 4, 1, 0],
        [3, 2, 4, 0, 1],
        [3, 2, 0, 4, 1],
        [3, 2, 4, 1, 0],
    ];
    for (i, id) in ids.sort.iter().enumerate() {
        let mut order: Vec<u16> = (0..5).collect();
        order.sort_by(|a, b| {
            if a == b {
                Ordering::Equal
            } else {
                compare_dta(&rows[*a as usize], &rows[*b as usize], *id, ids)
            }
        });
        if order != expected[i] {
            return Err(format!("original sort mismatch {i}: {order:?}").into());
        }
    }
    println!("WINFILE_ORIGINAL_PROOF_OK: 4 comparator modes, 5 wildcard cases");
    Ok(())
}
pub fn run() -> R<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let src=PathBuf::from(args.next().ok_or("usage: winfile-native SOURCE_ROOT [DIRECTORY | --directory DIRECTORY] [--filter SPEC] [--smoke|--proof]")?);
    let mut dir = None;
    let mut explicit = false;
    if args
        .peek()
        .is_some_and(|a| !a.to_string_lossy().starts_with('-'))
    {
        dir = args.next().map(PathBuf::from);
    }
    let mut spec = "*.*".to_string();
    let mut mode = "";
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--directory") if dir.is_none() => {
                dir = Some(PathBuf::from(args.next().ok_or("missing directory")?));
                explicit = true;
            }
            Some("--filter") => {
                spec = args
                    .next()
                    .ok_or("missing filter")?
                    .into_string()
                    .map_err(|_| "filter must be UTF-8")?
            }
            Some("--smoke") if mode.is_empty() => mode = "smoke",
            Some("--proof") if mode.is_empty() => mode = "proof",
            _ => return Err("invalid argument".into()),
        }
    }
    let dir = match dir {
        Some(p) if !explicit && mode.is_empty() && winfile_fs::legacy_scratch(&p) => {
            println!("WINFILE_LEGACY_START_HOME");
            winfile_fs::home()?
        }
        Some(p) => p,
        None => winfile_fs::home()?,
    };
    let ids = Ids::load(&src)?;
    proof(ids)?;
    winfile_tree::proof()?;
    let view_ids = ViewIds::load(&src)?;
    winfile_details::proof(view_ids)?;
    let l = List::load(dir, ids, view_ids, pattern(&spec)?)?;
    if mode == "proof" {
        for i in 0..l.ordered.len() {
            println!("{}", l.name(i));
        }
        return Ok(());
    }
    gui(&src, l, mode == "smoke")
}
