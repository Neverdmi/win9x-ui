//! Native Rust Paintbrush raster editor and resource loader.
use std::{
    fs,
    path::{Path, PathBuf},
};
use win31_linux::resource::{self, Entry, Menu};
pub use win31_linux::win16_frame::Bitmap;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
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
        // The historical palette is data, not C implementation. Its neutral
        // resource has one RGB triplet per line in original swatch order.
        let raw = fs::read_to_string(file_case(root, "PALETTE.RGB")?).map_err(|e| e.to_string())?;
        if raw.len() > 4096 {
            return Err("palette resource too large".into());
        }
        let mut values = Vec::new();
        for line in raw.lines().filter(|l| !l.trim().is_empty()) {
            let v = line
                .split_whitespace()
                .map(str::parse::<u8>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "invalid RGB channel")?;
            if v.len() != 3 {
                return Err("expected RGB triplet".into());
            }
            values.push(u32::from(v[0]) | (u32::from(v[1]) << 8) | (u32::from(v[2]) << 16));
        }
        let palette = values
            .try_into()
            .map_err(|_| "palette expected 28 colors")?;
        // Original toolbar bitmap contains 9 rows of 2 cells. These are
        // resource slot indices, not old C executable logic.
        let mut tools = [None; 18];
        for (slot, kind) in [
            (5, ToolKind::Erase),
            (6, ToolKind::Flood),
            (7, ToolKind::Brush),
            (9, ToolKind::Line),
            (10, ToolKind::Rectangle),
            (11, ToolKind::FillRectangle),
            (12, ToolKind::RoundRectangle),
            (13, ToolKind::FillRoundRectangle),
            (14, ToolKind::Oval),
            (15, ToolKind::FillOval),
        ] {
            tools[slot] = Some(kind);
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
pub mod raster {
    use super::*;

    fn index(image: &Bitmap, p: Point) -> Option<usize> {
        (p.x >= 0 && p.y >= 0 && p.x < image.width as i32 && p.y < image.height as i32)
            .then(|| p.y as usize * image.width as usize + p.x as usize)
    }

    fn stamp(image: &mut Bitmap, p: Point, width: i32, color: u32) {
        let l = (p.x - width / 2).max(0);
        let t = (p.y - width / 2).max(0);
        let r = (p.x - width / 2 + width).min(image.width as i32);
        let b = (p.y - width / 2 + width).min(image.height as i32);
        for y in t..b {
            let row = y as usize * image.width as usize;
            image.pixels[row + l as usize..row + r as usize].fill(color);
        }
    }

    // Integer line traversal touches every connected sample along the stroke.
    fn stroke(image: &mut Bitmap, a: Point, b: Point, width: i32, color: u32) {
        let (mut x, mut y) = (a.x, a.y);
        let dx = (b.x - a.x).abs();
        let dy = -(b.y - a.y).abs();
        let sx = (b.x - a.x).signum();
        let sy = (b.y - a.y).signum();
        let mut err = dx + dy;
        loop {
            stamp(image, Point { x, y }, width, color);
            if x == b.x && y == b.y {
                break;
            }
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

    fn constrained(start: Point, end: Point, line: bool) -> Point {
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let (ax, ay) = (dx.abs(), dy.abs());
        if line {
            // Select closest of the horizontal, vertical and diagonal axes.
            // tan(22.5 degrees) ~= 0.4142 (no floating point required).
            if ay * 1000 <= ax * 414 {
                return Point {
                    x: end.x,
                    y: start.y,
                };
            }
            if ax * 1000 <= ay * 414 {
                return Point {
                    x: start.x,
                    y: end.y,
                };
            }
            let n = (ax + ay) / 2;
            Point {
                x: start.x + dx.signum() * n,
                y: start.y + dy.signum() * n,
            }
        } else {
            let n = ax.max(ay);
            Point {
                x: start.x + if dx < 0 { -n } else { n },
                y: start.y + if dy < 0 { -n } else { n },
            }
        }
    }

    fn bounds(start: Point, end: Point) -> DrawRect {
        DrawRect::new(
            start.x.min(end.x),
            start.y.min(end.y),
            start.x.max(end.x) + 1,
            start.y.max(end.y) + 1,
        )
    }

    fn ellipse_contains(rect: DrawRect, p: Point) -> bool {
        let w = i64::from(rect.right - rect.left);
        let h = i64::from(rect.bottom - rect.top);
        let dx = i64::from(2 * p.x + 1 - rect.left - rect.right);
        let dy = i64::from(2 * p.y + 1 - rect.top - rect.bottom);
        dx * dx * h * h + dy * dy * w * w <= w * w * h * h
    }

    fn contains(rect: DrawRect, p: Point, kind: ToolKind, radius: i32) -> bool {
        if p.x < rect.left || p.x >= rect.right || p.y < rect.top || p.y >= rect.bottom {
            return false;
        }
        match kind {
            ToolKind::Oval | ToolKind::FillOval => ellipse_contains(rect, p),
            ToolKind::RoundRectangle | ToolKind::FillRoundRectangle => {
                let r = radius
                    .min((rect.right - rect.left) / 2)
                    .min((rect.bottom - rect.top) / 2);
                if r <= 0 {
                    return true;
                }
                // Straight edges with circular arcs at the four corners.
                let x = 2 * p.x + 1;
                let y = 2 * p.y + 1;
                let cx = x.clamp(2 * (rect.left + r), 2 * (rect.right - r));
                let cy = y.clamp(2 * (rect.top + r), 2 * (rect.bottom - r));
                (x - cx).pow(2) + (y - cy).pow(2) <= (2 * r).pow(2)
            }
            _ => true,
        }
    }

    fn shape(image: &mut Bitmap, rect: DrawRect, kind: ToolKind, width: i32, color: u32) {
        let inner = DrawRect::new(
            rect.left + width,
            rect.top + width,
            rect.right - width,
            rect.bottom - width,
        );
        let filled = matches!(
            kind,
            ToolKind::FillRectangle | ToolKind::FillRoundRectangle | ToolKind::FillOval
        );
        let radius = ((rect.right - rect.left).min(rect.bottom - rect.top) / 4).clamp(1, 16);
        // Pixel-center inclusion creates closed, contiguous shape outlines;
        // thick edges shrink the interior rather than drawing outside the box.
        for y in rect.top.max(0)..rect.bottom.min(image.height as i32) {
            for x in rect.left.max(0)..rect.right.min(image.width as i32) {
                let p = Point { x, y };
                if contains(rect, p, kind, radius)
                    && (filled || !contains(inner, p, kind, (radius - width).max(0)))
                {
                    let i = index(image, p).expect("clipped canvas pixel");
                    image.pixels[i] = color;
                }
            }
        }
    }

    fn flood(image: &mut Bitmap, start: Point, color: u32) {
        let i = index(image, start).expect("validated seed");
        let target = image.pixels[i];
        if color == target {
            return;
        }
        image.pixels[i] = color;
        let mut pending = vec![start];
        while let Some(p) = pending.pop() {
            for next in [
                Point { x: p.x - 1, y: p.y },
                Point { x: p.x + 1, y: p.y },
                Point { x: p.x, y: p.y - 1 },
                Point { x: p.x, y: p.y + 1 },
            ] {
                if let Some(i) = index(image, next) {
                    if image.pixels[i] == target {
                        image.pixels[i] = color;
                        pending.push(next);
                    }
                }
            }
        }
    }

    /// Commit a native operation atomically. Cancellation/no-op never
    /// replaces the one-step undo snapshot, dirty region or operation count.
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
            .copied()
            .flatten()
            .ok_or("tool not implemented")?;
        if points.is_empty()
            || points.len() > 4096
            || points.iter().any(|&p| editor.pixel(p).is_none())
            || !(1..=32).contains(&editor.thickness)
            || editor.foreground >= 28
            || editor.background >= 28
        {
            return Err("drawing input outside bounded canvas".into());
        }
        if cancel {
            return Ok(false);
        }
        let previous = editor.canvas.pixels.clone();
        let start = points[0];
        let mut end = *points.last().unwrap();
        let color = r
            .color(if kind == ToolKind::Erase {
                editor.background
            } else {
                editor.foreground
            })
            .unwrap();
        let width = i32::from(editor.thickness);
        match kind {
            ToolKind::Brush | ToolKind::Erase => {
                let width = if kind == ToolKind::Erase {
                    width * 4
                } else {
                    width
                };
                stamp(&mut editor.canvas, start, width, color);
                for pair in points.windows(2) {
                    stroke(&mut editor.canvas, pair[0], pair[1], width, color);
                }
            }
            ToolKind::Flood => flood(&mut editor.canvas, start, color),
            ToolKind::Line => {
                if shift {
                    end = constrained(start, end, true);
                }
                // The snapped endpoint may extend outside the raster; clip it.
                end.x = end.x.clamp(0, editor.canvas.width as i32 - 1);
                end.y = end.y.clamp(0, editor.canvas.height as i32 - 1);
                stroke(&mut editor.canvas, start, end, width, color);
            }
            _ => {
                if shift {
                    end = constrained(start, end, false);
                }
                shape(&mut editor.canvas, bounds(start, end), kind, width, color);
            }
        }
        let mut dirty = None::<DrawRect>;
        for (i, (&before, &after)) in previous.iter().zip(&editor.canvas.pixels).enumerate() {
            if before != after {
                let x = (i % editor.canvas.width as usize) as i32;
                let y = (i / editor.canvas.width as usize) as i32;
                dirty = Some(match dirty {
                    Some(d) => DrawRect::new(
                        d.left.min(x),
                        d.top.min(y),
                        d.right.max(x + 1),
                        d.bottom.max(y + 1),
                    ),
                    None => DrawRect::new(x, y, x + 1, y + 1),
                });
            }
        }
        if let Some(rect) = dirty {
            editor.undo = Some(previous);
            editor.dirty = vec![rect];
            editor.operations = editor.operations.saturating_add(1);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Invert only the selected cell of the original two-column toolbar.
    pub fn highlight(bitmap: &Bitmap, tool: usize) -> Result<Bitmap, String> {
        if tool >= 18
            || bitmap.width < 2
            || bitmap.height < 9
            || bitmap.pixels.len() != bitmap.width as usize * bitmap.height as usize
        {
            return Err("invalid toolbar bitmap/tool index".into());
        }
        let col = tool as u32 % 2;
        let row = tool as u32 / 2;
        let x0 = col * bitmap.width / 2;
        let x1 = (col + 1) * bitmap.width / 2;
        let y0 = row * bitmap.height / 9;
        let y1 = (row + 1) * bitmap.height / 9;
        let mut result = bitmap.clone();
        for y in y0..y1 {
            for x in x0..x1 {
                result.pixels[(y * bitmap.width + x) as usize] ^= 0xffffff;
            }
        }
        Ok(result)
    }
}
