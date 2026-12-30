//! Native Paintbrush host. The original source bodies are optional local C objects.
use std::{
    fs,
    path::{Path, PathBuf},
};
use win31_linux::abi::Defines;
use win31_linux::resource::{self, Entry, Menu};
pub use win31_linux::win16_frame::Bitmap;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl DrawRect {
    fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }
}
fn xrgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
fn read16(b: &[u8], o: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        b.get(o..o + 2).ok_or("short BMP")?.try_into().unwrap(),
    ))
}
fn read32(b: &[u8], o: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        b.get(o..o + 4).ok_or("short BMP")?.try_into().unwrap(),
    ))
}
/// Original resource files may use core or info-header bitmaps. The shared
/// frame decoder handles monochrome/4bpp; the additional formats serve wallpaper.
pub fn read_bitmap(bytes: &[u8]) -> Result<Bitmap, String> {
    if let Ok(b) = win31_linux::win16_frame::read_bitmap(bytes) {
        return Ok(b);
    }
    if bytes.get(..2) != Some(b"BM") || bytes.len() > 16 * 1024 * 1024 {
        return Err("bitmap size/type".into());
    }
    let offset = read32(bytes, 10)? as usize;
    let header = read32(bytes, 14)?;
    let (w, h, planes, bpp, entry, start, top, colors) = match header {
        12 => (
            read16(bytes, 18)? as u32,
            read16(bytes, 20)? as u32,
            read16(bytes, 22)?,
            read16(bytes, 24)?,
            3,
            26,
            false,
            0,
        ),
        40 => {
            let w = read32(bytes, 18)? as i32;
            let h = read32(bytes, 22)? as i32;
            if w <= 0 || h == 0 || h == i32::MIN || read32(bytes, 30)? != 0 {
                return Err("compressed or invalid info bitmap".into());
            }
            (
                w as u32,
                h.unsigned_abs(),
                read16(bytes, 26)?,
                read16(bytes, 28)?,
                4,
                54,
                h < 0,
                read32(bytes, 46)? as usize,
            )
        }
        _ => return Err("unsupported bitmap header".into()),
    };
    if w == 0 || h == 0 || w > 4096 || h > 4096 || planes != 1 || !matches!(bpp, 8 | 24 | 32) {
        return Err("unsupported bitmap depth/dimensions".into());
    }
    let mut palette = Vec::new();
    if bpp == 8 {
        let n = if colors == 0 { 256 } else { colors };
        if n > 256 || start + n * entry > offset {
            return Err("bad palette".into());
        }
        for i in 0..n {
            let p = start + i * entry;
            let c = bytes.get(p..p + 3).ok_or("short palette")?;
            palette.push(u32::from(c[0]) | u32::from(c[1]) << 8 | u32::from(c[2]) << 16);
        }
    }
    let stride = (w as usize * bpp as usize).div_ceil(32) * 4;
    let d = bytes
        .get(offset..offset + stride * h as usize)
        .ok_or("short raster")?;
    let mut pixels = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h as usize {
        let sy = if top { y } else { h as usize - 1 - y };
        let row = &d[sy * stride..(sy + 1) * stride];
        for x in 0..w as usize {
            let c = if bpp == 8 {
                *palette.get(row[x] as usize).ok_or("palette index")?
            } else {
                let p = x * (bpp as usize / 8);
                u32::from(row[p]) | u32::from(row[p + 1]) << 8 | u32::from(row[p + 2]) << 16
            };
            pixels.push(c);
        }
    }
    Ok(Bitmap {
        width: w,
        height: h,
        pixels,
    })
}
pub fn file_case(root: &Path, name: &str) -> Result<PathBuf, String> {
    if name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || matches!(name, "." | ".." | "")
    {
        return Err("invalid local resource name".into());
    }
    let p = root.join(name);
    if p.is_file() {
        return Ok(p);
    }
    let mut matches = fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name));
    let p = matches
        .next()
        .ok_or_else(|| format!("missing {name}"))?
        .path();
    if matches.next().is_some() || !p.is_file() {
        return Err("ambiguous resource".into());
    }
    Ok(p)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Brush,
    Erase,
    Line,
    Rectangle,
    FillRectangle,
    RoundRectangle,
    FillRoundRectangle,
    Oval,
    FillOval,
    Flood,
}
pub struct PaintResources {
    pub menu: Menu,
    pub toolbar: Bitmap,
    pub palette: [u32; 28],
    pub tools: [Option<ToolKind>; 18],
}
impl PaintResources {
    pub fn load(root: impl AsRef<Path>) -> Result<Self, String> {
        let root = root.as_ref();
        let defs = Defines::read(file_case(root, "PBRUSH.H")?).map_err(|e| e.to_string())?;
        let rc = file_case(&root.join("messages").join("usa"), "PBRUSH.RC")?;
        let raw = fs::read(rc).map_err(|e| e.to_string())?;
        let rc = String::from_utf8_lossy(&raw);
        let mut lines = rc.lines();
        let header = lines
            .find(|l| l.split_whitespace().next() == Some("pbrush2"))
            .ok_or("menu missing")?;
        let mut menu_text = format!("{header}\n");
        let mut depth = 0i32;
        let mut started = false;
        for l in lines {
            menu_text.push_str(l);
            menu_text.push('\n');
            let t = l.trim();
            if t.eq_ignore_ascii_case("begin") || t == "{" {
                depth += 1;
                started = true;
            }
            if t.eq_ignore_ascii_case("end") || t == "}" {
                depth -= 1;
                if started && depth == 0 {
                    break;
                }
            }
        }
        let menu = resource::parse_menu(&menu_text, "pbrush2").map_err(|e| e.to_string())?;
        let toolbar_line = rc
            .lines()
            .find(|l| l.split_whitespace().next() == Some("pToolbox"))
            .ok_or("tool bitmap missing")?;
        let toolbar = read_bitmap(
            &fs::read(file_case(
                root,
                toolbar_line.split_whitespace().last().unwrap(),
            )?)
            .map_err(|e| e.to_string())?,
        )?;
        let raw = fs::read(file_case(root, "WINDATA.C")?).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&raw);
        let start = text.find("defltColor[").ok_or("palette absent")?;
        let palette = text[start..]
            .split("};")
            .next()
            .ok_or("palette malformed")?;
        let mut values = Vec::new();
        for part in palette.split("RGB(").skip(1) {
            let v: Vec<u8> = part
                .split(')')
                .next()
                .ok_or("palette closing")?
                .split(',')
                .map(|v| v.trim().parse())
                .collect::<Result<_, _>>()
                .map_err(|_| "palette RGB")?;
            if v.len() != 3 {
                return Err("palette channels".into());
            }
            values.push(u32::from(v[0]) | (u32::from(v[1]) << 8) | (u32::from(v[2]) << 16));
        }
        let palette = values
            .try_into()
            .map_err(|_| "palette expected 28 colors")?;
        let mut tools = [None; 18];
        for (name, kind) in [
            ("BRUSHtool", ToolKind::Brush),
            ("ERASERtool", ToolKind::Erase),
            ("LINEtool", ToolKind::Line),
            ("RECTFRAMEtool", ToolKind::Rectangle),
            ("RECTFILLtool", ToolKind::FillRectangle),
            ("RNDRECTFRAMEtool", ToolKind::RoundRectangle),
            ("RNDRECTFILLtool", ToolKind::FillRoundRectangle),
            ("OVALFRAMEtool", ToolKind::Oval),
            ("OVALFILLtool", ToolKind::FillOval),
            ("ROLLERtool", ToolKind::Flood),
        ] {
            let id = defs
                .resolve(name)
                .ok_or_else(|| format!("missing tool {name}"))? as usize;
            if id >= tools.len() || tools[id].is_some() {
                return Err("invalid tool id".into());
            }
            tools[id] = Some(kind);
        }
        Ok(Self {
            menu,
            toolbar,
            palette,
            tools,
        })
    }
    pub fn id(&self, kind: ToolKind) -> Option<usize> {
        self.tools.iter().position(|&t| t == Some(kind))
    }
    pub fn color(&self, index: usize) -> Option<u32> {
        self.palette.get(index).map(|&c| xrgb(c))
    }
    pub fn menu_for_editor(&self, undo: bool) -> Menu {
        fn visit(entries: &mut [Entry], undo: bool) {
            for e in entries {
                match e {
                    Entry::Popup { entries, .. } => visit(entries, undo),
                    Entry::Item {
                        command, enabled, ..
                    } => {
                        *enabled = match command.as_str() {
                            "FILEnew" | "FILEexit" | "WINDOWtool" | "WINDOWpalette" => true,
                            "EDITundo" => undo,
                            _ => false,
                        };
                    }
                    _ => {}
                }
            }
        }
        let mut menu = self.menu.clone();
        visit(&mut menu.entries, undo);
        menu
    }
}

pub struct Editor {
    pub canvas: Bitmap,
    pub foreground: usize,
    pub background: usize,
    pub thickness: u16,
    undo: Option<Vec<u32>>,
    pub dirty: Vec<DrawRect>,
    pub operations: u32,
}
impl Editor {
    pub fn new(w: u32, h: u32) -> Result<Self, String> {
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return Err("canvas size".into());
        }
        Ok(Self {
            canvas: Bitmap {
                width: w,
                height: h,
                pixels: vec![0xffffff; w as usize * h as usize],
            },
            foreground: 1,
            background: 0,
            thickness: 1,
            undo: None,
            dirty: vec![],
            operations: 0,
        })
    }
    pub fn undo_available(&self) -> bool {
        self.undo.is_some()
    }
    pub fn undo(&mut self) -> bool {
        if let Some(p) = self.undo.take() {
            self.canvas.pixels = p;
            self.dirty.clear();
            true
        } else {
            false
        }
    }
    pub fn clear(&mut self) {
        self.undo = Some(self.canvas.pixels.clone());
        self.canvas.pixels.fill(0xffffff);
    }
    pub fn pixel(&self, p: Point) -> Option<u32> {
        if p.x < 0 || p.y < 0 || p.x >= self.canvas.width as i32 || p.y >= self.canvas.height as i32
        {
            return None;
        }
        self.canvas
            .pixels
            .get(p.y as usize * self.canvas.width as usize + p.x as usize)
            .copied()
    }
    /// Scratch-only BMP export. Fails if the destination already exists.
    pub fn save_new_bmp(&self, p: impl AsRef<Path>) -> Result<(), String> {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map_err(|e| e.to_string())?;
        let w = self.canvas.width;
        let h = self.canvas.height;
        let stride = (w * 3).div_ceil(4) * 4;
        let size = 54 + stride * h;
        let mut header = vec![0u8; 54];
        header[..2].copy_from_slice(b"BM");
        for (off, v) in [
            (2, size),
            (10, 54),
            (14, 40),
            (18, w),
            (22, h),
            (34, stride * h),
        ] {
            header[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        header[26..28].copy_from_slice(&1u16.to_le_bytes());
        header[28..30].copy_from_slice(&24u16.to_le_bytes());
        f.write_all(&header).map_err(|e| e.to_string())?;
        let mut row = vec![0; stride as usize];
        for y in (0..h as usize).rev() {
            for x in 0..w as usize {
                let c = self.canvas.pixels[y * w as usize + x];
                row[x * 3..x * 3 + 3].copy_from_slice(&[c as u8, (c >> 8) as u8, (c >> 16) as u8]);
            }
            f.write_all(&row).map_err(|e| e.to_string())?;
        }
        f.sync_all().map_err(|e| e.to_string())
    }
}

#[cfg(feature = "original-pbrush")]
pub mod original {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap, ffi::c_void, sync::Mutex};
    static SERIAL: Mutex<()> = Mutex::new(());
    const WM_LBUTTONUP: i32 = 0x0202;
    const WM_RBUTTONDOWN: i32 = 0x0204;
    #[derive(Clone, Copy)]
    enum Obj {
        Pen(Option<(u32, i32)>),
        Brush(Option<u32>),
    }
    #[derive(Clone, Copy)]
    struct Selection {
        pen: u16,
        brush: u16,
        rop: i32,
        bk_mode: i32,
        pos: Point,
    }
    struct Host {
        image: Bitmap,
        objects: BTreeMap<u16, Obj>,
        current: Selection,
        saved: Vec<Selection>,
        next: u16,
        end: Point,
        shift: bool,
        cancel: bool,
        dirty: Vec<DrawRect>,
        failed: bool,
    }
    impl Host {
        fn new(image: Bitmap, end: Point, shift: bool, cancel: bool) -> Self {
            let objects = BTreeMap::from([
                (1, Obj::Brush(None)),
                (2, Obj::Pen(None)),
                (3, Obj::Brush(Some(0xffffff))),
                (4, Obj::Pen(Some((0, 1)))),
            ]);
            Self {
                image,
                objects,
                current: Selection {
                    pen: 4,
                    brush: 3,
                    rop: 13,
                    bk_mode: 2,
                    pos: Point::default(),
                },
                saved: vec![],
                next: 5,
                end,
                shift,
                cancel,
                dirty: vec![],
                failed: false,
            }
        }
        fn create(&mut self, obj: Obj) -> u16 {
            let id = self.next;
            let Some(next) = id.checked_add(1) else {
                self.failed = true;
                return 0;
            };
            self.next = next;
            self.objects.insert(id, obj);
            id
        }
        fn brush(&self) -> Option<u32> {
            match self.objects[&self.current.brush] {
                Obj::Brush(c) => c,
                _ => None,
            }
        }
        fn pen(&self) -> Option<(u32, i32)> {
            match self.objects[&self.current.pen] {
                Obj::Pen(c) => c,
                _ => None,
            }
        }
        fn idx(&self, x: i32, y: i32) -> Option<usize> {
            if x < 0 || y < 0 || x >= self.image.width as i32 || y >= self.image.height as i32 {
                None
            } else {
                Some(y as usize * self.image.width as usize + x as usize)
            }
        }
        fn put(&mut self, x: i32, y: i32, color: u32) {
            if let Some(i) = self.idx(x, y) {
                self.image.pixels[i] = color;
            }
        }
        fn dot(&mut self, x: i32, y: i32, c: u32, w: i32) {
            for yy in y - w / 2..y - w / 2 + w {
                for xx in x - w / 2..x - w / 2 + w {
                    self.put(xx, yy, c)
                }
            }
        }
        fn line(&mut self, a: Point, b: Point, include_end: bool) {
            let Some((c, w)) = self.pen() else {
                return;
            };
            let mut x = a.x;
            let mut y = a.y;
            let dx = (b.x - x).abs();
            let sx = if x < b.x { 1 } else { -1 };
            let dy = -(b.y - y).abs();
            let sy = if y < b.y { 1 } else { -1 };
            let mut err = dx + dy;
            loop {
                if x == b.x && y == b.y {
                    if include_end {
                        self.dot(x, y, c, w);
                    }
                    break;
                }
                self.dot(x, y, c, w);
                let e = 2 * err;
                if e >= dy {
                    err += dy;
                    x += sx;
                }
                if e <= dx {
                    err += dx;
                    y += sy;
                }
            }
        }
        fn shape(&mut self, r: DrawRect, kind: u8, oval: (i32, i32)) -> bool {
            if r.left >= r.right || r.top >= r.bottom {
                return true;
            }
            let pen = self.pen();
            let brush = self.brush();
            let inside = |r: DrawRect, x: i32, y: i32| {
                if x < r.left || x >= r.right || y < r.top || y >= r.bottom {
                    return false;
                }
                if kind == 0 {
                    return true;
                }
                if kind == 1 {
                    let ww = i64::from(r.right - r.left);
                    let hh = i64::from(r.bottom - r.top);
                    let dx = i64::from(2 * x + 1 - r.left - r.right);
                    let dy = i64::from(2 * y + 1 - r.top - r.bottom);
                    return dx * dx * hh * hh + dy * dy * ww * ww <= ww * ww * hh * hh;
                }
                let rx = oval.0.max(1).min(r.right - r.left);
                let ry = oval.1.max(1).min(r.bottom - r.top);
                let dx = (2 * x + 1).clamp(2 * r.left + rx, 2 * r.right - rx) - (2 * x + 1);
                let dy = (2 * y + 1).clamp(2 * r.top + ry, 2 * r.bottom - ry) - (2 * y + 1);
                let (dx, dy, rx, ry) = (i64::from(dx), i64::from(dy), i64::from(rx), i64::from(ry));
                dx * dx * ry * ry + dy * dy * rx * rx <= rx * rx * ry * ry
            };
            for y in r.top.max(0)..r.bottom.min(self.image.height as i32) {
                for x in r.left.max(0)..r.right.min(self.image.width as i32) {
                    if inside(r, x, y) {
                        let edge = pen.is_some_and(|(_, w)| {
                            !inside(
                                DrawRect::new(r.left + w, r.top + w, r.right - w, r.bottom - w),
                                x,
                                y,
                            )
                        });
                        if let Some(c) = if edge { pen.map(|v| v.0) } else { brush } {
                            self.put(x, y, c);
                        }
                    }
                }
            }
            true
        }
        fn polygon(&mut self, p: &[Point], fill: bool) {
            if p.len() < 2 {
                return;
            }
            if fill {
                if let Some(c) = self.brush() {
                    let (l, r, t, b) = p.iter().fold(
                        (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
                        |(l, r, t, b), p| (l.min(p.x), r.max(p.x), t.min(p.y), b.max(p.y)),
                    );
                    for y in t.max(0)..b.min(self.image.height as i32) {
                        for x in l.max(0)..r.min(self.image.width as i32) {
                            let mut in_poly = false;
                            let (xx, yy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                            for i in 0..p.len() {
                                let a = p[i];
                                let b = p[(i + 1) % p.len()];
                                let (ax, ay, bx, by) =
                                    (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
                                if (ay > yy) != (by > yy)
                                    && xx < (bx - ax) * (yy - ay) / (by - ay) + ax
                                {
                                    in_poly = !in_poly;
                                }
                            }
                            if in_poly {
                                self.put(x, y, c);
                            }
                        }
                    }
                }
            }
            for w in p.windows(2) {
                self.line(w[0], w[1], true);
            }
            if fill {
                self.line(p[p.len() - 1], p[0], true);
            }
        }
        fn flood(&mut self, x: i32, y: i32, target: u32) -> bool {
            let Some(i) = self.idx(x, y) else {
                return false;
            };
            let Some(color) = self.brush() else {
                return false;
            };
            if self.image.pixels[i] != target || color == target {
                return true;
            }
            self.image.pixels[i] = color;
            let mut p = vec![(x, y)];
            while let Some((x, y)) = p.pop() {
                for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if let Some(i) = self.idx(x, y) {
                        if self.image.pixels[i] == target {
                            self.image.pixels[i] = color;
                            p.push((x, y));
                        }
                    }
                }
            }
            true
        }
    }
    thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
    fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
        HOST.with_borrow_mut(|s| f(s.as_mut().expect("Paintbrush callback outside native call")))
    }
    extern "C" {
        fn pbrush_native_tool(
            tool: i32,
            width: i32,
            palette: *const u32,
            fg: i32,
            bg: i32,
            x: i32,
            y: i32,
        );
        fn pbrush_native_brush(x1: i32, y1: i32, x2: i32, y2: i32, diameter: i32);
        fn pbrush_native_tool_highlight(tool: i32);
    }
    pub fn draw(
        editor: &mut Editor,
        r: &PaintResources,
        tool: usize,
        points: &[Point],
        shift: bool,
        cancel: bool,
    ) -> Result<bool, String> {
        let kind = r
            .tools
            .get(tool)
            .and_then(|v| *v)
            .ok_or("tool not implemented")?;
        if points.is_empty()
            || points.len() > 4096
            || points.iter().any(|&p| editor.pixel(p).is_none())
            || editor.thickness == 0
            || editor.thickness > 32
            || editor.foreground >= 28
            || editor.background >= 28
        {
            return Err("drawing input outside bounded canvas".into());
        }
        let _serial = SERIAL.lock().map_err(|_| "paintbrush bridge lock")?;
        let previous = editor.canvas.pixels.clone();
        let start = points[0];
        let end = *points.last().unwrap();
        let image = Bitmap {
            width: editor.canvas.width,
            height: editor.canvas.height,
            pixels: std::mem::take(&mut editor.canvas.pixels),
        };
        let mut h = Host::new(image, end, shift, cancel);
        if matches!(kind, ToolKind::Brush | ToolKind::Erase) {
            let index = if kind == ToolKind::Erase {
                editor.background
            } else {
                editor.foreground
            };
            let brush = h.create(Obj::Brush(r.color(index)));
            h.current.brush = brush;
            h.current.pen = 2;
        }
        HOST.with_borrow_mut(|slot| *slot = Some(h));
        unsafe {
            if matches!(kind, ToolKind::Brush | ToolKind::Erase) {
                if !cancel {
                    let diameter = if kind == ToolKind::Erase {
                        i32::from(editor.thickness) * 4
                    } else {
                        i32::from(editor.thickness)
                    };
                    if points.len() == 1 {
                        pbrush_native_brush(start.x, start.y, start.x, start.y, diameter);
                    } else {
                        for p in points.windows(2) {
                            pbrush_native_brush(p[0].x, p[0].y, p[1].x, p[1].y, diameter);
                        }
                    }
                }
            } else if kind != ToolKind::Flood || !cancel {
                pbrush_native_tool(
                    tool as i32,
                    i32::from(editor.thickness),
                    r.palette.as_ptr(),
                    editor.foreground as i32,
                    editor.background as i32,
                    start.x,
                    start.y,
                );
            }
        }
        let h = HOST.with_borrow_mut(|slot| slot.take().unwrap());
        if h.failed || !h.saved.is_empty() {
            editor.canvas.pixels = previous;
            return Err("original drawing encountered unsupported GDI call".into());
        }
        let changed = h.image.pixels != previous;
        editor.canvas = h.image;
        if changed {
            editor.undo = Some(previous);
            editor.dirty = h.dirty;
            editor.operations += 1;
        }
        Ok(changed)
    }
    pub fn highlight(bitmap: &Bitmap, tool: usize) -> Result<Bitmap, String> {
        if tool >= 18 {
            return Err("tool index".into());
        }
        let _s = SERIAL.lock().map_err(|_| "paintbrush bridge lock")?;
        HOST.with_borrow_mut(|s| {
            *s = Some(Host::new(bitmap.clone(), Point::default(), false, false))
        });
        unsafe { pbrush_native_tool_highlight(tool as i32) };
        let s = HOST.with_borrow_mut(|s| s.take().unwrap());
        if s.failed {
            Err("toolbar original inversion failed".into())
        } else {
            Ok(s.image)
        }
    }
    #[no_mangle]
    extern "C" fn pbrush_host_track(r: *mut DrawRect, flags: *mut u16) -> i32 {
        if r.is_null() || flags.is_null() {
            return WM_RBUTTONDOWN;
        }
        with(|s| {
            unsafe {
                (*r).right = s.end.x;
                (*r).bottom = s.end.y;
                *flags = if s.shift { 4 } else { 0 };
            }
            if s.cancel {
                WM_RBUTTONDOWN
            } else {
                WM_LBUTTONUP
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_display(_w: u16) -> u16 {
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_save(_dc: u16) -> i32 {
        with(|s| {
            s.saved.push(s.current);
            s.saved.len() as i32
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_restore(_dc: u16, id: i32) -> i32 {
        with(|s| {
            if id == -1 || id == s.saved.len() as i32 {
                if let Some(v) = s.saved.pop() {
                    s.current = v;
                    1
                } else {
                    s.failed = true;
                    0
                }
            } else {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_window_rect(_w: u16, r: *mut DrawRect) -> i32 {
        if r.is_null() {
            return 0;
        }
        with(|s| unsafe { *r = DrawRect::new(0, 0, s.image.width as i32, s.image.height as i32) });
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_client_rect(w: u16, r: *mut DrawRect) -> i32 {
        pbrush_host_window_rect(w, r)
    }
    #[no_mangle]
    extern "C" fn pbrush_host_set_brush_org(_dc: u16, _x: i32, _y: i32) -> u32 {
        0
    }
    #[no_mangle]
    extern "C" fn pbrush_host_set_rop(_dc: u16, mode: i32) -> i32 {
        with(|s| std::mem::replace(&mut s.current.rop, mode))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_get_rop(_dc: u16) -> i32 {
        with(|s| s.current.rop)
    }
    #[no_mangle]
    extern "C" fn pbrush_host_create_pen(style: i32, w: i32, c: u32) -> u16 {
        with(|s| {
            if style == 6 && (1..=32).contains(&w) {
                s.create(Obj::Pen(Some((xrgb(c), w))))
            } else {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_create_brush(c: u32) -> u16 {
        with(|s| s.create(Obj::Brush(Some(xrgb(c)))))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_select(_dc: u16, h: u16) -> u16 {
        with(|s| match s.objects.get(&h) {
            Some(Obj::Brush(_)) => std::mem::replace(&mut s.current.brush, h),
            Some(Obj::Pen(_)) => std::mem::replace(&mut s.current.pen, h),
            None => {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_stock(i: i32) -> u16 {
        match i {
            5 => 1,
            8 => 2,
            0 => 3,
            _ => with(|s| {
                s.failed = true;
                0
            }),
        }
    }
    #[no_mangle]
    extern "C" fn pbrush_host_delete(h: u16) -> i32 {
        with(|s| {
            if h < 5 || s.current.brush == h || s.current.pen == h || s.objects.remove(&h).is_none()
            {
                s.failed = true;
                0
            } else {
                1
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_release(_w: u16, _dc: u16) -> i32 {
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_bk_mode(_dc: u16, m: i32) -> i32 {
        with(|s| std::mem::replace(&mut s.current.bk_mode, m))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_rectangle(_dc: u16, l: i32, t: i32, r: i32, b: i32) -> i32 {
        with(|s| i32::from(s.shape(DrawRect::new(l, t, r, b), 0, (0, 0))))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_ellipse(_dc: u16, l: i32, t: i32, r: i32, b: i32) -> i32 {
        with(|s| i32::from(s.shape(DrawRect::new(l, t, r, b), 1, (0, 0))))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_round_rect(
        _dc: u16,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        x: i32,
        y: i32,
    ) -> i32 {
        with(|s| i32::from(s.shape(DrawRect::new(l, t, r, b), 2, (x, y))))
    }
    #[no_mangle]
    extern "C" fn pbrush_host_move(_dc: u16, x: i32, y: i32) -> u32 {
        with(|s| {
            let p = std::mem::replace(&mut s.current.pos, Point { x, y });
            (p.x as u16 as u32) | (p.y as u16 as u32) << 16
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_line(_dc: u16, x: i32, y: i32) -> i32 {
        with(|s| {
            let a = s.current.pos;
            let b = Point { x, y };
            s.line(a, b, false);
            s.current.pos = b;
            1
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_polygon(_dc: u16, p: *const Point, n: i32) -> i32 {
        if p.is_null() || !(2..=16).contains(&n) {
            return 0;
        }
        let pts = unsafe { std::slice::from_raw_parts(p, n as usize) };
        with(|s| s.polygon(pts, true));
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_polyline(_dc: u16, p: *const Point, n: i32) -> i32 {
        if p.is_null() || !(2..=16).contains(&n) {
            return 0;
        }
        let pts = unsafe { std::slice::from_raw_parts(p, n as usize) };
        with(|s| s.polygon(pts, false));
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_copy_rect(o: *mut DrawRect, p: *const DrawRect) -> i32 {
        if o.is_null() || p.is_null() {
            return 0;
        }
        unsafe {
            *o = *p;
        }
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_inflate(r: *mut DrawRect, x: i32, y: i32) -> i32 {
        if r.is_null() {
            return 0;
        }
        unsafe {
            (*r).left -= x;
            (*r).right += x;
            (*r).top -= y;
            (*r).bottom += y;
        }
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_intersect(
        o: *mut DrawRect,
        a: *const DrawRect,
        b: *const DrawRect,
    ) -> i32 {
        if o.is_null() || a.is_null() || b.is_null() {
            return 0;
        }
        let (a, b) = unsafe { (*a, *b) };
        let r = DrawRect::new(
            a.left.max(b.left),
            a.top.max(b.top),
            a.right.min(b.right),
            a.bottom.min(b.bottom),
        );
        unsafe {
            *o = if r.left < r.right && r.top < r.bottom {
                r
            } else {
                DrawRect::default()
            }
        };
        i32::from(r.left < r.right && r.top < r.bottom)
    }
    #[no_mangle]
    extern "C" fn pbrush_host_window_org(_dc: u16, _x: i32, _y: i32) -> u32 {
        0
    }
    #[no_mangle]
    extern "C" fn pbrush_host_lp_to_dp(_dc: u16, _p: *mut Point, _n: i32) -> i32 {
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_dirty(l: i32, t: i32, w: i32, h: i32) {
        with(|s| {
            let r = if (l | t | w | h) == 0 {
                DrawRect::new(0, 0, s.image.width as i32, s.image.height as i32)
            } else {
                DrawRect::new(l, t, l + w, t + h)
            };
            s.dirty.push(r);
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_message(_id: i32, _p: *const c_void, _flags: i32) {
        with(|s| s.failed = true)
    }
    #[no_mangle]
    extern "C" fn pbrush_host_pixel(_dc: u16, x: i32, y: i32) -> u32 {
        with(|s| {
            s.idx(x, y)
                .map(|i| xrgb(s.image.pixels[i]))
                .unwrap_or(u32::MAX)
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_flood(_dc: u16, x: i32, y: i32, c: u32, style: u16) -> i32 {
        with(|s| {
            if style == 1 {
                i32::from(s.flood(x, y, xrgb(c)))
            } else {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn pbrush_host_load_cursor(_h: u16, _id: i32) -> u16 {
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_set_cursor(_h: u16) -> u16 {
        1
    }
    #[no_mangle]
    extern "C" fn pbrush_host_invert_rect(_dc: u16, r: *const DrawRect) -> i32 {
        if r.is_null() {
            return 0;
        }
        let r = unsafe { *r };
        with(|s| {
            for y in r.top.max(0)..r.bottom.min(s.image.height as i32) {
                for x in r.left.max(0)..r.right.min(s.image.width as i32) {
                    let i = s.idx(x, y).unwrap();
                    s.image.pixels[i] ^= 0xffffff;
                }
            }
        });
        1
    }
}
