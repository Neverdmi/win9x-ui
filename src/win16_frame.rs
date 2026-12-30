//! Native host drawing bridge for an optional set of original USER routines.
//! All driver resources are loaded from caller-provided local files at runtime.
use std::{
    fs,
    path::{Path, PathBuf},
};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl FrameRect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}
fn le16(b: &[u8], p: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        b.get(p..p + 2).ok_or("short bitmap")?.try_into().unwrap(),
    ))
}
fn le32(b: &[u8], p: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        b.get(p..p + 4).ok_or("short bitmap")?.try_into().unwrap(),
    ))
}
/// Supports uncompressed 1/4-bpp CORE and INFO driver bitmaps. BGR palette
/// entries become XRGB8888. Bitmap rows are decoded in visual top-down order.
pub fn read_bitmap(bytes: &[u8]) -> Result<Bitmap, String> {
    if bytes.get(..2) != Some(b"BM") || bytes.len() > 2 * 1024 * 1024 {
        return Err("not a supported bitmap".into());
    }
    let offset = le32(bytes, 10)? as usize;
    let header = le32(bytes, 14)?;
    let (width, height, planes, bpp, entry, palette_start, top_down, colors) = match header {
        12 => (
            u32::from(le16(bytes, 18)?),
            u32::from(le16(bytes, 20)?),
            le16(bytes, 22)?,
            le16(bytes, 24)?,
            3,
            26,
            false,
            0,
        ),
        40 => {
            let width = le32(bytes, 18)? as i32;
            let height = le32(bytes, 22)? as i32;
            if width <= 0 || height == 0 || height == i32::MIN || le32(bytes, 30)? != 0 {
                return Err("compressed or invalid INFO bitmap".into());
            }
            (
                width as u32,
                height.unsigned_abs(),
                le16(bytes, 26)?,
                le16(bytes, 28)?,
                4,
                54,
                height < 0,
                le32(bytes, 46)? as usize,
            )
        }
        _ => return Err("unsupported bitmap header".into()),
    };
    if width == 0
        || height == 0
        || width > 2048
        || height > 2048
        || planes != 1
        || !matches!(bpp, 1 | 4)
    {
        return Err("bitmap dimensions/format unsupported".into());
    }
    let count = if colors == 0 { 1usize << bpp } else { colors };
    if count > (1usize << bpp) || palette_start + entry * count > offset {
        return Err("bitmap palette length".into());
    }
    let mut palette = Vec::new();
    for i in 0..count {
        let p = palette_start + i * entry;
        let d = bytes.get(p..p + 3).ok_or("short palette")?;
        palette.push(u32::from(d[0]) | u32::from(d[1]) << 8 | u32::from(d[2]) << 16);
    }
    let stride = (width as usize * bpp as usize).div_ceil(32) * 4;
    let data = bytes
        .get(offset..offset + stride * height as usize)
        .ok_or("truncated raster")?;
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height as usize {
        let row = if top_down { y } else { height as usize - 1 - y };
        let data = &data[row * stride..(row + 1) * stride];
        for x in 0..width as usize {
            let i = if bpp == 1 {
                (data[x / 8] >> (7 - x % 8)) & 1
            } else {
                (data[x / 2] >> if x % 2 == 0 { 4 } else { 0 }) & 15
            };
            pixels.push(*palette.get(i as usize).ok_or("palette index")?);
        }
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}
fn case_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name == ".."
        || name == "."
    {
        return Err("unsafe resource name".into());
    }
    let direct = parent.join(name);
    if direct.is_file() {
        return Ok(direct);
    }
    let mut matches = fs::read_dir(parent)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name));
    let p = matches
        .next()
        .ok_or_else(|| format!("resource missing: {name}"))?
        .path();
    if matches.next().is_some() || !p.is_file() {
        return Err("ambiguous resource".into());
    }
    Ok(p)
}
#[cfg(feature = "original-win16-frame")]
fn xrgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}

#[derive(Clone)]
pub struct FrameTheme {
    pub colors: [u32; 21], // Win16 COLORREF
    pub border_x: i32,
    pub border_y: i32,
    pub sizing_count: i32, // original startup profile default is 3
    atlas: [Bitmap; 4],    // system menu, minimize, maximize, restore
    #[cfg(feature = "original-win16-frame")]
    offsets: [i32; 4],
}
impl FrameTheme {
    /// Read the actual display-driver palette and named caption bitmap resources.
    pub fn load(config: impl AsRef<Path>, rc: impl AsRef<Path>) -> Result<Self, String> {
        let text = fs::read_to_string(config).map_err(|e| e.to_string())?;
        let mut rgb = Vec::new();
        let mut bx = None;
        let mut by = None;
        let mut palette = false;
        for ln in text.lines() {
            let (code, comment) = ln.split_once(';').unwrap_or((ln, ""));
            if comment.contains("Default system color values") {
                palette = true;
            }
            let mut parts = code.split_whitespace();
            match parts.next().map(str::to_ascii_lowercase).as_deref() {
                Some("dw") => {
                    if let Some(v) = parts.next().and_then(|v| v.parse::<i32>().ok()) {
                        if comment.trim_start().starts_with("cxBorder") {
                            bx = Some(v);
                        }
                        if comment.trim_start().starts_with("cyBorder") {
                            by = Some(v);
                        }
                    }
                }
                Some("rgb") if palette => {
                    let vals: Vec<u8> = parts
                        .collect::<String>()
                        .split(',')
                        .map(|v| v.parse::<u8>())
                        .collect::<Result<_, _>>()
                        .map_err(|_| "palette RGB")?;
                    if vals.len() != 3 {
                        return Err("palette RGB count".into());
                    }
                    rgb.push(
                        u32::from(vals[0]) | (u32::from(vals[1]) << 8) | (u32::from(vals[2]) << 16),
                    );
                }
                _ => {}
            }
        }
        if rgb.len() != 19 {
            return Err(format!(
                "expected 19 driver palette values, got {}",
                rgb.len()
            ));
        }
        // The USER layer adds these two nondriver system colors.
        rgb.extend([0, 0x00ffffff]);
        let colors = rgb.try_into().unwrap();
        let border_x = bx
            .filter(|v| (1..=4).contains(v))
            .ok_or("unsupported horizontal border")?;
        let border_y = by
            .filter(|v| (1..=4).contains(v))
            .ok_or("unsupported vertical border")?;
        let rc = rc.as_ref();
        let root = rc.parent().ok_or("resource directory")?;
        let rctext = String::from_utf8_lossy(&fs::read(rc).map_err(|e| e.to_string())?).to_string();
        let mut bitmaps = Vec::new();
        for id in ["OBM_CLOSE", "OBM_REDUCE", "OBM_ZOOM", "OBM_RESTORE"] {
            let l = rctext
                .lines()
                .find(|l| l.split_whitespace().next() == Some(id))
                .ok_or_else(|| format!("driver item missing {id}"))?;
            let file = l
                .split_whitespace()
                .last()
                .ok_or("resource filename")?
                .trim_matches('"');
            bitmaps.push(read_bitmap(
                &fs::read(case_file(root, file)?).map_err(|e| e.to_string())?,
            )?);
        }
        let atlas: [Bitmap; 4] = bitmaps.try_into().unwrap();
        if atlas[0].width % 2 != 0 || atlas.iter().any(|b| b.height != atlas[0].height) {
            return Err("unsupported caption glyph geometry".into());
        }
        #[cfg(feature = "original-win16-frame")]
        let offsets = {
            let mut offsets = [0; 4];
            for i in 1..4 {
                offsets[i] = offsets[i - 1] + atlas[i - 1].width as i32;
            }
            offsets
        };
        Ok(Self {
            colors,
            border_x,
            border_y,
            sizing_count: 3,
            atlas,
            #[cfg(feature = "original-win16-frame")]
            offsets,
        })
    }
    pub fn button_size(&self) -> (u32, u32) {
        (self.atlas[0].width / 2, self.atlas[0].height)
    }
    pub fn caption_height(&self, font_height: u16) -> u32 {
        (self.atlas[0].height + self.border_y as u32).max(font_height as u32) + self.border_y as u32
    }
    pub fn glyph_bitmap(&self, index: usize) -> Option<&Bitmap> {
        self.atlas.get(index)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct CaptionStyle {
    pub visible: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub caption: bool,
    pub modal_dialog: bool,
    pub sizing_border: bool,
    pub sysmenu: bool,
    pub minimize_button: bool,
    pub maximize_button: bool,
    pub mdi_child: bool,
}
impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            visible: true,
            minimized: false,
            maximized: false,
            caption: true,
            modal_dialog: false,
            sizing_border: true,
            sysmenu: true,
            minimize_button: true,
            maximize_button: true,
            mdi_child: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct PushButton {
    pub rect: FrameRect,
    pub default: bool,
    pub pressed: bool,
}
#[derive(Clone, Debug)]
pub struct TextRun {
    pub x: i32,
    pub y: i32,
    pub clip: FrameRect,
    pub color: u32,
    pub text: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionGlyph {
    SystemMenu,
    Minimize,
    Maximize,
    Restore,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphRun {
    pub kind: CaptionGlyph,
    pub rect: FrameRect,
}
#[derive(Clone, Debug)]
pub struct FrameImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
    pub text: Vec<TextRun>,
    pub client_rect: FrameRect,
    pub caption_rect: Option<FrameRect>,
    pub glyphs: Vec<GlyphRun>,
    pub pattern_blits: u32,
    pub bitmap_blits: u32,
    pub frame_fallbacks: u32,
}
impl FrameImage {
    pub fn pixel(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        };
        self.pixels
            .get(y as usize * self.width as usize + x as usize)
            .copied()
    }
    /// PPM of the native original frame raster. Caption text is a separate
    /// drawing command so the chosen display backend can use its measured font.
    pub fn write_ppm(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(fs::File::create(path)?);
        write!(f, "P6\n{} {}\n255\n", self.width, self.height)?;
        for &p in &self.pixels {
            f.write_all(&[(p >> 16) as u8, (p >> 8) as u8, p as u8])?;
        }
        f.flush()
    }
}
#[cfg(feature = "original-win16-frame")]
pub mod original {
    use super::*;
    use std::{
        cell::RefCell,
        ffi::{c_char, c_void},
        sync::Mutex,
    };
    const PATCOPY: i32 = 0x00f00021;
    const PATINVERT: i32 = 0x005a0049;
    const SRCCOPY: u32 = 0x00cc0020;
    static SERIAL: Mutex<()> = Mutex::new(());
    struct State {
        theme: FrameTheme,
        img: FrameImage,
        style: CaptionStyle,
        selected: u16,
        title: Vec<u8>,
        font_w: u16,
        font_h: u16,
        text_color: u32,
        bk_color: u32,
        bk_mode: i32,
        failed: bool,
        frame_flags: u16,
    }
    thread_local! {static HOST:RefCell<Option<State>>=const{RefCell::new(None)};}
    fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
        HOST.with_borrow_mut(|s| f(s.as_mut().expect("frame host callback outside call")))
    }
    impl State {
        fn brush(&self, h: u16, x: i32, y: i32) -> Option<u32> {
            match h {
                1..=21 => Some(xrgb(self.theme.colors[usize::from(h) - 1])),
                22 => Some(if (x + y) & 1 == 0 { 0 } else { 0xffffff }),
                23 => Some(0xffffff),
                _ => None,
            }
        }
        fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, brush: u16, rop: i32) -> bool {
            if w == 0 || h == 0 {
                return true;
            }
            if w < 0
                || h < 0
                || !matches!(rop, PATCOPY | PATINVERT)
                || self.brush(brush, 0, 0).is_none()
            {
                self.failed = true;
                return false;
            }
            let x0 = x.max(0);
            let y0 = y.max(0);
            let x1 = x.saturating_add(w).min(self.img.width as i32);
            let y1 = y.saturating_add(h).min(self.img.height as i32);
            if x0 >= x1 || y0 >= y1 {
                return true;
            }
            for row in y0..y1 {
                for col in x0..x1 {
                    let p = row as usize * self.img.width as usize + col as usize;
                    let color = self.brush(brush, col, row).unwrap();
                    self.img.pixels[p] = if rop == PATCOPY {
                        color
                    } else {
                        self.img.pixels[p] ^ color
                    };
                }
            }
            self.img.pattern_blits += 1;
            true
        }
        fn bitmap(&mut self, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32) -> bool {
            if w <= 0 || h <= 0 {
                return false;
            }
            let Some(idx) = (0..4).rev().find(|&i| sx >= self.theme.offsets[i]) else {
                self.failed = true;
                return false;
            };
            let start = sx - self.theme.offsets[idx];
            let b = &self.theme.atlas[idx];
            if start < 0 || sy < 0 || start + w > b.width as i32 || sy + h > b.height as i32 {
                self.failed = true;
                return false;
            }
            for yy in 0..h {
                for xx in 0..w {
                    let dx = x + xx;
                    let dy = y + yy;
                    if dx >= 0
                        && dy >= 0
                        && dx < self.img.width as i32
                        && dy < self.img.height as i32
                    {
                        self.img.pixels[dy as usize * self.img.width as usize + dx as usize] = b
                            .pixels
                            [((sy + yy) as usize * b.width as usize) + (start + xx) as usize];
                    }
                }
            }
            self.img.glyphs.push(GlyphRun {
                kind: match idx {
                    0 => CaptionGlyph::SystemMenu,
                    1 => CaptionGlyph::Minimize,
                    2 => CaptionGlyph::Maximize,
                    _ => CaptionGlyph::Restore,
                },
                rect: FrameRect::new(x, y, x + w, y + h),
            });
            self.img.bitmap_blits += 1;
            true
        }
    }
    extern "C" {
        fn win16_frame_configure(
            colors: *const u32,
            bx: i32,
            by: i32,
            sizing: i32,
            sx: i32,
            sy: i32,
            font_h: i32,
            close_x: i32,
            reduce_x: i32,
            zoom_x: i32,
            restore_x: i32,
            reduce_width: i32,
            zoom_width: i32,
            restore_width: i32,
        );
        fn win16_frame_draw_caption(active: i32);
        fn win16_frame_client_rect(rect: *mut FrameRect);
        fn win16_frame_draw_button(rect: *mut FrameRect, default: i32, pressed: i32, bk: u16);
    }
    pub fn render(
        theme: &FrameTheme,
        width: u32,
        height: u32,
        title: &str,
        font: (u16, u16),
        style: CaptionStyle,
        active: bool,
        buttons: &[PushButton],
    ) -> Result<FrameImage, String> {
        if width < 32
            || height < 32
            || width > 4096
            || height > 4096
            || width
                .checked_mul(height)
                .is_none_or(|n| n > 16 * 1024 * 1024)
            || !(1..=8).contains(&theme.sizing_count)
            || font.0 == 0
            || font.1 == 0
            || font.0 > 128
            || font.1 > 128
            || !title.is_ascii()
            || title.contains('\0')
            || title.len() > 78
            || buttons.len() > 128
        {
            return Err("invalid bounded frame geometry/title/font".into());
        }
        for b in buttons {
            let r = b.rect;
            if r.left < 0
                || r.top < 0
                || r.right > width as i32
                || r.bottom > height as i32
                || r.right - r.left < 8 * theme.border_x
                || r.bottom - r.top < 8 * theme.border_y
            {
                return Err("button rectangle too small or outside frame".into());
            }
        }
        let _serial = SERIAL.lock().map_err(|_| "frame host lock poisoned")?;
        let bg = xrgb(theme.colors[5]);
        let colors = theme.colors;
        let (sx, sy) = theme.button_size();
        HOST.with_borrow_mut(|slot| {
            *slot = Some(State {
                theme: theme.clone(),
                img: FrameImage {
                    width,
                    height,
                    pixels: vec![bg; width as usize * height as usize],
                    text: vec![],
                    glyphs: vec![],
                    caption_rect: None,
                    client_rect: FrameRect::new(0, 0, width as i32, height as i32),
                    pattern_blits: 0,
                    bitmap_blits: 0,
                    frame_fallbacks: 0,
                },
                style,
                selected: 6,
                title: title.as_bytes().to_vec(),
                font_w: font.0,
                font_h: font.1,
                text_color: theme.colors[8],
                bk_color: theme.colors[5],
                bk_mode: 2,
                failed: false,
                frame_flags: 0,
            })
        });
        unsafe {
            win16_frame_configure(
                colors.as_ptr(),
                theme.border_x,
                theme.border_y,
                theme.sizing_count,
                sx as i32,
                sy as i32,
                i32::from(font.1),
                theme.offsets[0],
                theme.offsets[1],
                theme.offsets[2],
                theme.offsets[3],
                theme.atlas[1].width as i32,
                theme.atlas[2].width as i32,
                theme.atlas[3].width as i32,
            );
            let mut rect = FrameRect::new(0, 0, width as i32, height as i32);
            win16_frame_client_rect(&mut rect);
            with(|s| s.img.client_rect = rect);
            win16_frame_draw_caption(i32::from(active));
            for button in buttons {
                let mut r = button.rect;
                win16_frame_draw_button(
                    &mut r,
                    i32::from(button.default),
                    i32::from(button.pressed),
                    6,
                );
            }
        }
        let out = HOST.with_borrow_mut(|slot| slot.take().unwrap());
        if out.failed || out.selected != 6 {
            return Err(
                "original draw requested unsupported operation or failed to restore selection"
                    .into(),
            );
        }
        Ok(out.img)
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_select(dc: u16, brush: u16) -> u16 {
        with(|s| {
            if dc == 1 && s.brush(brush, 0, 0).is_some() {
                std::mem::replace(&mut s.selected, brush)
            } else {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_unrealize(brush: u16) -> i32 {
        with(|s| i32::from(s.brush(brush, 0, 0).is_some()))
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_fast(
        _dc: u16,
        _r: *mut FrameRect,
        _w: i32,
        _h: i32,
        _rop: i32,
    ) -> i32 {
        with(|s| {
            s.img.frame_fallbacks += 1;
            0
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_pat(dc: u16, x: i32, y: i32, w: i32, h: i32, rop: i32) -> i32 {
        with(|s| {
            if dc != 1 {
                s.failed = true;
                return 0;
            }
            i32::from(s.fill(x, y, w, h, s.selected, rop))
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_fill(dc: u16, r: *const FrameRect, brush: u16) -> i32 {
        if r.is_null() {
            return 0;
        }
        let r = unsafe { *r };
        with(|s| {
            if dc != 1 {
                s.failed = true;
                return 0;
            }
            if brush == 3 || brush == 4 {
                s.img.caption_rect = Some(r);
            }
            i32::from(s.fill(
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                brush,
                PATCOPY,
            ))
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_copy_rect(out: *mut FrameRect, input: *const FrameRect) -> i32 {
        if out.is_null() || input.is_null() {
            return 0;
        }
        unsafe {
            *out = *input;
        }
        1
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_inflate_rect(r: *mut FrameRect, dx: i32, dy: i32) -> i32 {
        if r.is_null() {
            return 0;
        }
        unsafe {
            (*r).left -= dx;
            (*r).right += dx;
            (*r).top -= dy;
            (*r).bottom += dy;
        }
        1
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_offset_rect(r: *mut FrameRect, dx: i32, dy: i32) -> i32 {
        if r.is_null() {
            return 0;
        }
        unsafe {
            (*r).left += dx;
            (*r).right += dx;
            (*r).top += dy;
            (*r).bottom += dy;
        }
        1
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_test_wf(_h: *mut c_void, mask: u16) -> i32 {
        with(|s| match mask {
            0x06c0 => {
                if s.style.caption {
                    0xc0
                } else if s.style.modal_dialog {
                    0x40
                } else {
                    0x80
                }
            }
            0x0720 => {
                if s.style.minimized {
                    0x20
                } else {
                    0
                }
            }
            0x0801 => i32::from(s.style.modal_dialog),
            0x0604 => {
                if s.style.sizing_border {
                    4
                } else {
                    0
                }
            }
            0x0602 => {
                if s.style.minimize_button {
                    2
                } else {
                    0
                }
            }
            0x0601 => i32::from(s.style.maximize_button),
            0x0608 => {
                if s.style.sysmenu {
                    8
                } else {
                    0
                }
            }
            0x0701 => i32::from(s.style.maximized),
            0x0680 => {
                if s.style.caption || !s.style.modal_dialog {
                    0x80
                } else {
                    0
                }
            }
            0x0620 | 0x0610 => 0, // no non-client scrollbars in this bounded host
            _ => {
                s.failed = true;
                0
            }
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_visible(_h: *mut c_void, _p: i32) -> i32 {
        with(|s| i32::from(s.style.visible))
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_child(_h: *mut c_void) -> i32 {
        with(|s| i32::from(s.style.mdi_child))
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_window_rect(_h: *mut c_void, r: *mut FrameRect) -> i32 {
        if r.is_null() {
            return 0;
        }
        with(|s| unsafe {
            *r = FrameRect::new(0, 0, s.img.width as i32, s.img.height as i32);
        });
        1
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_bk_color(_dc: u16, c: i32) -> i32 {
        with(|s| std::mem::replace(&mut s.bk_color, c as u32) as i32)
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_text_color(_dc: u16, c: i32) -> i32 {
        with(|s| std::mem::replace(&mut s.text_color, c as u32) as i32)
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_blt(
        dc: u16,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: u16,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32 {
        with(|s| {
            if dc != 1 || src != 2 || rop != SRCCOPY {
                s.failed = true;
                0
            } else {
                i32::from(s.bitmap(x, y, w, h, sx, sy))
            }
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_text_copy(
        _name: *mut c_char,
        _dst: *mut c_char,
        _count: i32,
    ) -> i32 {
        with(|s| s.failed = true);
        0
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_window_text(
        _h: *mut c_void,
        dst: *mut c_char,
        count: i32,
    ) -> i32 {
        if dst.is_null() || count <= 0 {
            return 0;
        }
        with(|s| {
            let n = s.title.len().min(count as usize - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(s.title.as_ptr(), dst.cast::<u8>(), n);
                *dst.add(n) = 0;
            }
            n as i32
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_text_extent(_dc: u16, _text: *mut c_char, count: i32) -> u32 {
        with(|s| u32::from(s.font_h) << 16 | (u32::from(s.font_w) * count.max(0) as u32).min(65535))
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_bk_mode(_dc: u16, mode: i32) -> i32 {
        with(|s| std::mem::replace(&mut s.bk_mode, mode))
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_text_out(
        dc: u16,
        x: i32,
        y: i32,
        flags: u16,
        r: *const FrameRect,
        txt: *const c_char,
        count: i32,
        dx: *const i32,
    ) -> i32 {
        if r.is_null()
            || txt.is_null()
            || count < 0
            || count > 78
            || !dx.is_null()
            || dc != 1
            || flags != 4
        {
            return with(|s| {
                s.failed = true;
                0
            });
        }
        let bytes = unsafe { std::slice::from_raw_parts(txt.cast::<u8>(), count as usize) };
        let text = String::from_utf8_lossy(bytes).into_owned();
        let clip = unsafe { *r };
        with(|s| {
            s.img.text.push(TextRun {
                x,
                y,
                clip,
                color: xrgb(s.text_color),
                text,
            });
            1
        })
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_clr_wf(_h: *mut c_void, mask: u16) {
        with(|s| s.frame_flags &= !mask);
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_set_wf(_h: *mut c_void, mask: u16) {
        with(|s| s.frame_flags |= mask);
    }
    #[no_mangle]
    extern "C" fn win16_frame_host_get_menu(_h: *mut c_void) -> u16 {
        0
    } // client owns menu
    #[no_mangle]
    extern "C" fn win16_frame_host_menu_compute(
        _m: u16,
        _h: *mut c_void,
        _y: i32,
        _x: i32,
        _w: i32,
    ) -> i32 {
        with(|s| s.failed = true);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut b = vec![0; 40];
        b[0..2].copy_from_slice(b"BM");
        b[2..6].copy_from_slice(&40u32.to_le_bytes());
        b[10..14].copy_from_slice(&32u32.to_le_bytes());
        b[14..18].copy_from_slice(&12u32.to_le_bytes());
        b[18..20].copy_from_slice(&2u16.to_le_bytes());
        b[20..22].copy_from_slice(&2u16.to_le_bytes());
        b[22..24].copy_from_slice(&1u16.to_le_bytes());
        b[24..26].copy_from_slice(&1u16.to_le_bytes());
        b[29..32].copy_from_slice(&[0, 0, 255]); // red palette entry BGR
        b[32] = 0x40; // bottom row black, red
        b[36] = 0x80; // top row red, black
        b
    }
    #[test]
    fn decode_bottom_up_mono_bitmap() {
        let img = read_bitmap(&fixture()).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(img.pixels, [0xff0000, 0, 0, 0xff0000]);
    }
    #[test]
    fn reject_truncated_and_unsupported_bitmap() {
        let mut b = fixture();
        assert!(read_bitmap(&b[..39]).is_err());
        b[24..26].copy_from_slice(&8u16.to_le_bytes());
        assert!(read_bitmap(&b).is_err());
    }
}
