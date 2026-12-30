//! Bounded decoder for original uncompressed indexed BMP and DIB resources.
//! No original bitmap bytes are included in this repository.
use std::{error::Error, path::Path};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u16,
    pub height: u16,
    pub palette: Vec<[u8; 3]>,
    pub indices: Vec<u8>,
}
fn u16le(b: &[u8], i: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(i..i + 2).ok_or("bitmap header")?.try_into()?,
    ))
}
fn u32le(b: &[u8], i: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(i..i + 4).ok_or("bitmap header")?.try_into()?,
    ))
}
impl Bitmap {
    pub fn load(path: &Path) -> Result<Self> {
        let f = std::fs::metadata(path)?;
        if f.len() > 4 * 1024 * 1024 {
            return Err("bitmap file limit".into());
        }
        Self::decode(&std::fs::read(path)?)
    }
    pub fn decode(b: &[u8]) -> Result<Self> {
        let is_bmp = b.starts_with(b"BM");
        let base = if is_bmp { 14 } else { 0 };
        let hdr = u32le(b, base)? as usize;
        let (w, h, planes, depth, colors, entry) = match hdr {
            12 => (
                i32::from(u16le(b, base + 4)?),
                i32::from(u16le(b, base + 6)?),
                u16le(b, base + 8)?,
                u16le(b, base + 10)? as usize,
                0usize,
                3usize,
            ),
            40 => {
                if u32le(b, base + 16)? != 0 {
                    return Err("unsupported bitmap compression".into());
                }
                (
                    u32le(b, base + 4)? as i32,
                    u32le(b, base + 8)? as i32,
                    u16le(b, base + 12)?,
                    u16le(b, base + 14)? as usize,
                    u32le(b, base + 32)? as usize,
                    4usize,
                )
            }
            _ => return Err("unsupported bitmap header".into()),
        };
        if !(1..=1024).contains(&w) || h == 0 || h == i32::MIN || h.abs() > 4096 || planes != 1 {
            return Err("unsupported bitmap geometry".into());
        }
        if !matches!(depth, 1 | 4 | 8) {
            return Err("unsupported indexed bitmap depth".into());
        }
        let n = colors;
        let n = if n == 0 { 1usize << depth } else { n };
        if n > 1usize << depth || n == 0 {
            return Err("invalid bitmap palette".into());
        }
        let palette = (0..n)
            .map(|i| {
                let p = base + hdr + entry * i;
                let a = b.get(p..p + entry).ok_or("truncated palette")?;
                Ok([a[2], a[1], a[0]])
            })
            .collect::<Result<Vec<_>>>()?;
        let off = if is_bmp {
            u32le(b, 10)? as usize
        } else {
            base + hdr + n * entry
        };
        let palette_end = base + hdr + n * entry;
        if off < palette_end {
            return Err("bitmap pixel offset".into());
        }
        let height = h.unsigned_abs() as usize;
        let width = w as usize;
        let stride = ((width * depth + 31) / 32) * 4;
        let pixels = b
            .get(off..off.checked_add(stride * height).ok_or("bitmap overflow")?)
            .ok_or("truncated bitmap pixels")?;
        let mut indices = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = if h > 0 { height - 1 - y } else { y };
            let src = &pixels[row * stride..(row + 1) * stride];
            for x in 0..width {
                let val = match depth {
                    1 => (src[x / 8] >> (7 - x % 8)) & 1,
                    4 => {
                        if x % 2 == 0 {
                            src[x / 2] >> 4
                        } else {
                            src[x / 2] & 15
                        }
                    }
                    8 => src[x],
                    _ => unreachable!(),
                };
                if val as usize >= palette.len() {
                    return Err("invalid palette index".into());
                }
                indices.push(val);
            }
        }
        Ok(Self {
            width: width as u16,
            height: height as u16,
            palette,
            indices,
        })
    }
    pub fn tile(&self, y: u16, h: u16) -> Result<Self> {
        if h == 0 || u32::from(y) + u32::from(h) > u32::from(self.height) {
            return Err("tile bounds".into());
        }
        let w = self.width as usize;
        Ok(Self {
            width: self.width,
            height: h,
            palette: self.palette.clone(),
            indices: self.indices[y as usize * w..(y + h) as usize * w].to_vec(),
        })
    }
    /// A sprite sheet stored with logical index 0 at the bottom.
    pub fn bottom_tile(&self, index: u16, h: u16) -> Result<Self> {
        let bottom = (u32::from(index) + 1) * u32::from(h);
        if bottom > u32::from(self.height) {
            return Err("sprite index".into());
        }
        self.tile((u32::from(self.height) - bottom) as u16, h)
    }
}

/// Upload one original bitmap into a server pixmap using its exact indexed colors.
#[cfg(feature = "x11")]
pub fn upload(
    c: &x11rb::rust_connection::RustConnection,
    drawable: u32,
    depth: u8,
    colormap: u32,
    image: &Bitmap,
) -> Result<u32> {
    use x11rb::{connection::Connection, protocol::xproto::*};
    let pix = c.generate_id()?;
    c.create_pixmap(depth, pix, drawable, image.width, image.height)?
        .check()?;
    let gc = c.generate_id()?;
    c.create_gc(gc, pix, &CreateGCAux::new())?.check()?;
    let w = image.width as usize;
    let mut rects: Vec<Vec<Rectangle>> = (0..image.palette.len()).map(|_| Vec::new()).collect();
    for y in 0..image.height as usize {
        let row = &image.indices[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            let n = row[x] as usize;
            let mut r = x + 1;
            while r < w && row[r] == row[x] {
                r += 1
            }
            rects[n].push(Rectangle {
                x: x as i16,
                y: y as i16,
                width: (r - x) as u16,
                height: 1,
            });
            x = r;
        }
    }
    for (rgb, rs) in image.palette.iter().zip(rects) {
        if rs.is_empty() {
            continue;
        }
        let color = c
            .alloc_color(
                colormap,
                u16::from(rgb[0]) * 257,
                u16::from(rgb[1]) * 257,
                u16::from(rgb[2]) * 257,
            )?
            .reply()?
            .pixel;
        c.change_gc(gc, &ChangeGCAux::new().foreground(color))?
            .check()?;
        for batch in rs.chunks(4096) {
            c.poly_fill_rectangle(pix, gc, batch)?.check()?;
        }
    }
    c.free_gc(gc)?.check()?;
    Ok(pix)
}
