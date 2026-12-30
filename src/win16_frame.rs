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

/// Single monochrome Win16 cursor: transparent pixels are None, visible
/// black/white pixels are Some(true)/Some(false). The original AND/XOR
/// masks are decoded top-down, preserving the cursor's hotspot.
#[derive(Debug, PartialEq, Eq)]
pub struct MonoCursor {
    pub width: u16,
    pub height: u16,
    pub hot_x: u16,
    pub hot_y: u16,
    pub pixels: Vec<Option<bool>>,
}

pub fn read_mono_cursor(bytes: &[u8]) -> Result<MonoCursor, String> {
    if bytes.len() < 22 || le16(bytes, 0)? != 0 || le16(bytes, 2)? != 2 || le16(bytes, 4)? != 1 {
        return Err("expected a single Win16 CUR image".into());
    }
    let (width, height) = (u16::from(bytes[6]), u16::from(bytes[7]));
    let (hot_x, hot_y) = (le16(bytes, 10)?, le16(bytes, 12)?);
    if !(1..=64).contains(&width)
        || !(1..=64).contains(&height)
        || hot_x >= width
        || hot_y >= height
    {
        return Err("invalid monochrome cursor geometry".into());
    }
    let len = le32(bytes, 14)? as usize;
    let offset = le32(bytes, 18)? as usize;
    let end = offset.checked_add(len).ok_or("cursor range overflow")?;
    if offset < 22 {
        return Err("cursor overlaps directory".into());
    }
    let dib = bytes.get(offset..end).ok_or("truncated cursor image")?;
    if le32(dib, 0)? != 40
        || le32(dib, 4)? != u32::from(width)
        || le32(dib, 8)? != 2 * u32::from(height)
        || le16(dib, 12)? != 1
        || le16(dib, 14)? != 1
        || le32(dib, 16)? != 0
        || dib.get(40..48) != Some(&[0, 0, 0, 0, 255, 255, 255, 0])
    {
        return Err("unsupported Win16 cursor DIB".into());
    }
    let stride = usize::from(width).div_ceil(32) * 4;
    let size = stride * usize::from(height);
    let xor = dib.get(48..48 + size).ok_or("short XOR mask")?;
    let and = dib.get(48 + size..48 + 2 * size).ok_or("short AND mask")?;
    let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height));
    for y in 0..usize::from(height) {
        let row = (usize::from(height) - 1 - y) * stride;
        for x in 0..usize::from(width) {
            let bit = 0x80 >> (x % 8);
            let a = and[row + x / 8] & bit != 0;
            let q = xor[row + x / 8] & bit != 0;
            pixels.push(match (a, q) {
                (false, false) => Some(true),
                (false, true) => Some(false),
                (true, false) => None,
                (true, true) => return Err("X11 core cursor cannot invert screen pixels".into()),
            });
        }
    }
    if !pixels.iter().any(Option::is_some) {
        return Err("original cursor is empty".into());
    }
    Ok(MonoCursor {
        width,
        height,
        hot_x,
        hot_y,
        pixels,
    })
}

pub fn load_normal_cursor(rc: impl AsRef<Path>) -> Result<MonoCursor, String> {
    let rc = rc.as_ref();
    let root = rc.parent().ok_or("cursor resource directory")?;
    let bytes = fs::read(rc).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text
        .lines()
        .find(|line| line.split_whitespace().next() == Some("OCR_NORMAL"))
        .ok_or("driver resource OCR_NORMAL is missing")?;
    let name = line
        .split_whitespace()
        .last()
        .ok_or("cursor filename")?
        .trim_matches('"');
    read_mono_cursor(&fs::read(case_file(root, name)?).map_err(|e| e.to_string())?)
}

#[derive(Clone)]
pub struct FrameTheme {
    pub colors: [u32; 21], // Win16 COLORREF
    pub border_x: i32,
    pub border_y: i32,
    pub sizing_count: i32, // original startup profile default is 3
    atlas: [Bitmap; 4],    // system menu, minimize, maximize, restore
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
        Ok(Self {
            colors,
            border_x,
            border_y,
            sizing_count: 3,
            atlas,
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_win16_cursor_masks_hotspot_and_orientation() {
        let mut bytes = vec![0u8; 22 + 48 + 16];
        bytes[2] = 2;
        bytes[4] = 1;
        bytes[6] = 2;
        bytes[7] = 2;
        bytes[10] = 1;
        bytes[14..18].copy_from_slice(&64u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&22u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&40u32.to_le_bytes());
        bytes[26..30].copy_from_slice(&2u32.to_le_bytes());
        bytes[30..34].copy_from_slice(&4u32.to_le_bytes());
        bytes[34] = 1;
        bytes[36] = 1;
        bytes[66..69].copy_from_slice(&[255, 255, 255]);
        bytes[70] = 0x40; // bottom: transparent, white
        bytes[78] = 0x80;
        let cursor = read_mono_cursor(&bytes).unwrap();
        assert_eq!(
            (cursor.width, cursor.height, cursor.hot_x, cursor.hot_y),
            (2, 2, 1, 0)
        );
        assert_eq!(cursor.pixels, [Some(true), Some(true), None, Some(false)]);
        assert!(read_mono_cursor(&bytes[..bytes.len() - 1]).is_err());
        bytes[70] |= 0x80; // inverted pixel is not an X11 core cursor
        assert!(read_mono_cursor(&bytes).is_err());
    }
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
