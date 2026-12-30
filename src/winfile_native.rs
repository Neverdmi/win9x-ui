//! Local File Manager native platform adapter. New Rust code only.
use std::cmp::Ordering;
use std::ffi::{c_char, c_int, c_void, CStr, CString, OsStr};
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
extern "C" {
    fn CompareDTA(a: u16, b: u16, sort: u16, dta: *const Dta) -> c_int;
    fn MatchFile(filename: *const c_char, spec: *const c_char) -> c_int;
}
#[no_mangle]
extern "C" fn GlobalLock(h: *mut c_void) -> *mut c_void {
    h
}
#[no_mangle]
extern "C" fn GlobalUnlock(_: *mut c_void) -> c_int {
    0
}
#[no_mangle]
unsafe extern "C" fn lstrcmp(a: *const c_char, b: *const c_char) -> c_int {
    order(
        CStr::from_ptr(a)
            .to_bytes()
            .cmp(CStr::from_ptr(b).to_bytes()),
    )
}
#[no_mangle]
unsafe extern "C" fn lstrcmpi(a: *const c_char, b: *const c_char) -> c_int {
    let a = CStr::from_ptr(a)
        .to_bytes()
        .iter()
        .map(|b| b.to_ascii_uppercase());
    let b = CStr::from_ptr(b)
        .to_bytes()
        .iter()
        .map(|b| b.to_ascii_uppercase());
    order(a.cmp(b))
}
fn order(v: Ordering) -> c_int {
    match v {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
#[no_mangle]
unsafe extern "C" fn AnsiNext(s: *const c_char) -> *const c_char {
    if *s == 0 {
        s
    } else {
        s.add(1)
    }
}
#[no_mangle]
extern "C" fn IsDBCSLeadByte(_: u8) -> c_int {
    0
}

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
fn matches_filename(bytes: &[u8], pattern: &CString) -> bool {
    let Ok(name) = CString::new(bytes.iter().map(u8::to_ascii_uppercase).collect::<Vec<_>>())
    else {
        return false;
    };
    // The original helper requires null-terminated, uppercased ANSI strings.
    unsafe { MatchFile(name.as_ptr(), pattern.as_ptr()) != 0 }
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
            path: path.canonicalize()?,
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
        for e in fs::read_dir(&self.path)? {
            if entries.len() == MAX_ENTRIES {
                truncated = true;
                break;
            }
            let e = e?;
            let n = name_bytes(&e.file_name());
            let mt = fs::symlink_metadata(e.path())?;
            let dir = mt.file_type().is_dir();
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
        let ptr = self.entries.as_ptr();
        let id = self.ids.sort[self.sort];
        self.ordered.sort_by(|a, b| {
            if a == b {
                return Ordering::Equal;
            }
            // CompareDTA is the separately compiled original function. The
            // only self-comparison guard avoids its parent-row asymmetry.
            unsafe { CompareDTA(*a, *b, id, ptr) }.cmp(&0)
        });
        self.selected = None;
        self.offset = 0;
    }
    fn open_path(&mut self, path: PathBuf) -> R<()> {
        let old = self.path.clone();
        self.path = path;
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
        let bytes = s
            .chars()
            .map(|c| {
                if matches!(c, ' '..='~') {
                    c as u8
                } else {
                    b'?'
                }
            })
            .take(254)
            .collect::<Vec<_>>();
        let mut data = vec![bytes.len() as u8, 0];
        data.extend(bytes);
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.c.poly_text8(self.w, self.gc, x, y, &data)?.check()?;
        Ok(())
    }
    fn visible_lines(&self) -> usize {
        self.height.saturating_sub(90) as usize / ROW_HEIGHT as usize
    }
    fn tree_width(&self, panes: Panes) -> u16 {
        match panes {
            Panes::Both => (self.width / 3).min(220),
            Panes::Tree => self.width.saturating_sub(8),
            Panes::Directory => 0,
        }
    }
    fn clipped_text(&self, x: i16, y: i16, s: &str, pixel: u32, max_px: u16) -> R<()> {
        let show = s.chars().take(max_px as usize / 6).collect::<String>();
        self.text(x, y, &show, pixel)
    }
    fn draw(&self, menu: &State, list: &List, tree: &Tree, panes: Panes) -> R<()> {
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
        self.text(8, start - 6, &list.path.to_string_lossy(), self.ink)?;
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
            "{} objects{} | filter: {} | read-only",
            list.ordered.len(),
            if list.truncated || tree.limited {
                " (limited)"
            } else {
                ""
            },
            list.filter.to_string_lossy()
        );
        self.text(8, self.height.saturating_sub(6) as i16, &footer, self.ink)?;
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
        self.c.flush()?;
        Ok(())
    }
}
fn keysyms(ui: &Ui, key: u8) -> R<Vec<u32>> {
    Ok(ui.c.get_keyboard_mapping(key, 1)?.reply()?.keysyms)
}
fn gui(source: &Path, mut list: List, smoke: bool) -> R<()> {
    let mut menu = State::new(original_menu(source)?);
    let wm = Defines::read(source.join("WINFILE.H"))?;
    let mut ui = Ui::new()?;
    let mut tree = Tree::new(&list.path)?;
    let mut panes = Panes::Both;
    ui.draw(&menu, &list, &tree, panes)?;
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
    let mut last_click: Option<(usize, u32)> = None;
    loop {
        match ui.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => ui.draw(&menu, &list, &tree, panes)?,
            Event::ConfigureNotify(e) if e.window == ui.w => {
                ui.width = e.width;
                ui.height = e.height;
                ui.draw(&menu, &list, &tree, panes)?;
            }
            Event::ClientMessage(e)
                if e.type_ == ui.wm_protocols && e.data.as_data32()[0] == ui.wm_delete =>
            {
                break
            }
            Event::ButtonPress(e) => {
                let tree_area = panes != Panes::Directory
                    && (panes == Panes::Tree || e.event_x < (ui.tree_width(panes) as i16 + 4));
                if e.detail == 4 || e.detail == 5 {
                    let (offset, count) = if tree_area {
                        (&mut tree.offset, tree.visible.len())
                    } else {
                        (&mut list.offset, list.ordered.len())
                    };
                    if e.detail == 4 {
                        *offset = offset.saturating_sub(3);
                    } else {
                        *offset = (*offset + 3).min(count.saturating_sub(ui.visible_lines()));
                    }
                } else if e.detail == 1 {
                    let was_open = menu.is_open();
                    match menu.click(e.event_x, e.event_y) {
                        Action::Command(c) => {
                            if c == "IDM_VOTHER" {
                                list.view =
                                    winfile_details::show(source, ui.w, list.view_ids, list.view)?;
                                let chars =
                                    ui.width.saturating_sub(ui.tree_width(panes) + 14) as usize / 6;
                                println!(
                                    "WINFILE_COLUMNS {}",
                                    list.view_ids.format_header(list.view, chars)
                                );
                            } else if matches!(
                                c.as_str(),
                                "IDM_BOTH" | "IDM_TREEONLY" | "IDM_DIRONLY"
                            ) {
                                panes = match c.as_str() {
                                    "IDM_BOTH" => Panes::Both,
                                    "IDM_TREEONLY" => Panes::Tree,
                                    _ => Panes::Directory,
                                };
                                println!("WINFILE_PANES {c}");
                            } else if c == "IDM_EXPONE" {
                                if let Err(e) = tree.expand(tree.selected) {
                                    eprintln!("WINFILE_TREE_ERROR {e}");
                                }
                            } else if c == "IDM_COLLAPSE" {
                                tree.collapse(tree.selected);
                            } else if let Some(id) = wm.resolve(&c) {
                                if !list.command(id)? {
                                    break;
                                }
                                tree.sync(&list.path)?;
                            }
                            last_click = None;
                        }
                        Action::Redraw => {}
                        Action::None if !was_open => {
                            let y = e.event_y - (BAR_H as i16 + 20 + ROW_HEIGHT);
                            if y >= 0 {
                                if tree_area {
                                    let idx = tree.offset + (y / ROW_HEIGHT) as usize;
                                    if let Some(&i) = tree.visible.get(idx) {
                                        let (depth, _, maybe, _) = tree.row(i).unwrap();
                                        let marker = 10 + 14 * i16::from(depth);
                                        if maybe && e.event_x >= marker && e.event_x < marker + 12 {
                                            let previous = tree.selected;
                                            if let Err(err) = tree.toggle(i) {
                                                eprintln!("WINFILE_TREE_ERROR {err}");
                                            } else if previous != tree.selected {
                                                let path =
                                                    tree.path(tree.selected).unwrap().to_path_buf();
                                                if let Err(err) = list.open_path(path) {
                                                    eprintln!("WINFILE_TREE_ERROR {err}");
                                                    tree.sync(&list.path)?;
                                                }
                                            }
                                        } else if let Some(path) =
                                            tree.path(i).map(Path::to_path_buf)
                                        {
                                            match list.open_path(path) {
                                                Ok(()) => {
                                                    tree.select(i)?;
                                                    println!(
                                                        "WINFILE_TREE_OPEN {}",
                                                        list.path.display()
                                                    );
                                                }
                                                Err(err) => eprintln!("WINFILE_TREE_ERROR {err}"),
                                            }
                                        }
                                        last_click = None;
                                    }
                                } else if panes != Panes::Tree {
                                    let idx = list.offset + (y / ROW_HEIGHT) as usize;
                                    if idx < list.ordered.len() {
                                        list.selected = Some(idx);
                                        if let Some((old, time)) = last_click {
                                            if old == idx && e.time.wrapping_sub(time) < 450 {
                                                list.open_selected()?;
                                                tree.sync(&list.path)?;
                                                last_click = None;
                                            } else {
                                                last_click = Some((idx, e.time));
                                            }
                                        } else {
                                            last_click = Some((idx, e.time));
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                ui.draw(&menu, &list, &tree, panes)?;
            }
            Event::KeyPress(e) => {
                let k = keysyms(&ui, e.detail)?;
                if k.contains(&0xff1b) {
                    if menu.is_open() {
                        menu.close();
                    } else {
                        break;
                    }
                } else if k.contains(&0xff0d) {
                    list.open_selected()?;
                    tree.sync(&list.path)?;
                } else if k.contains(&0xffc2) {
                    list.reload()?;
                    tree = Tree::new(&list.path)?;
                }
                ui.draw(&menu, &list, &tree, panes)?;
            }
            Event::DestroyNotify(e) if e.window == ui.w => break,
            _ => {}
        }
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
                unsafe { CompareDTA(*a, *b, *id, rows.as_ptr()) }.cmp(&0)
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
    let mut a = std::env::args().skip(1);
    let src =
        PathBuf::from(a.next().ok_or(
            "usage: winfile-native SOURCE_ROOT DIRECTORY [--filter SPEC] [--smoke|--proof]",
        )?);
    let dir = PathBuf::from(a.next().ok_or("missing directory")?);
    let mut spec = "*.*".to_string();
    let mut mode = "";
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--filter" => spec = a.next().ok_or("missing filter")?,
            "--smoke" if mode.is_empty() => mode = "smoke",
            "--proof" if mode.is_empty() => mode = "proof",
            _ => return Err("invalid argument".into()),
        }
    }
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
