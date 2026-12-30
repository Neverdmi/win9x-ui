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

/// A centered, aspect-correct viewport for historic logical-pixel interfaces.
/// Inverse hit testing uses exactly the same integer mapping as presentation.
#[cfg(feature = "x11")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    logical_width: u16,
    logical_height: u16,
}
#[cfg(feature = "x11")]
impl Viewport {
    pub fn fit(logical_width: u16, logical_height: u16, width: u16, height: u16) -> Self {
        // Limit interpolation work to 3x native size and X11's signed drawing
        // coordinate range; ordinary desktop sizes are far below this bound.
        let width = width.max(1).min(i16::MAX as u16);
        let height = height.max(1).min(i16::MAX as u16);
        let lw = u32::from(logical_width.max(1));
        let lh = u32::from(logical_height.max(1));
        let cap_w = u32::from(width).min(lw * 3);
        let cap_h = u32::from(height).min(lh * 3);
        let (dw, dh) = if cap_w * lh <= cap_h * lw {
            (cap_w, (cap_w * lh / lw).max(1))
        } else {
            ((cap_h * lw / lh).max(1), cap_h)
        };
        let (dw, dh) = (dw as u16, dh as u16);
        Self {
            x: ((width - dw) / 2) as i16,
            y: ((height - dh) / 2) as i16,
            width: dw,
            height: dh,
            logical_width: logical_width.max(1),
            logical_height: logical_height.max(1),
        }
    }
    pub fn logical(&self, x: i16, y: i16) -> Option<(i16, i16)> {
        let x = i32::from(x) - i32::from(self.x);
        let y = i32::from(y) - i32::from(self.y);
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            return None;
        }
        Some((
            (x as u32 * u32::from(self.logical_width) / u32::from(self.width)) as i16,
            (y as u32 * u32::from(self.logical_height) / u32::from(self.height)) as i16,
        ))
    }
}

/// A native-size X11 backing canvas. No per-size sprite copies are retained.
/// Scaling is nearest-neighbour, in bounded row batches; exact 1x uses the
/// X server's copy_area directly. This preserves the original palette, font,
/// and sprite/bitmap edges without adding a compositor or image dependency.
#[cfg(feature = "x11")]
pub struct ClassicCanvas {
    drawable: u32,
    width: u16,
    height: u16,
    depth: u8,
}
#[cfg(feature = "x11")]
impl ClassicCanvas {
    pub fn new(
        c: &x11rb::rust_connection::RustConnection,
        root: u32,
        depth: u8,
        width: u16,
        height: u16,
    ) -> Result<Self> {
        use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
        if width == 0 || height == 0 || width > 1024 || height > 1024 {
            return Err("classic logical canvas bounds".into());
        }
        let drawable = c.generate_id()?;
        c.create_pixmap(depth, drawable, root, width, height)?
            .check()?;
        Ok(Self {
            drawable,
            width,
            height,
            depth,
        })
    }
    pub fn drawable(&self) -> u32 {
        self.drawable
    }
    pub fn set_size(
        &mut self,
        c: &x11rb::rust_connection::RustConnection,
        root: u32,
        width: u16,
        height: u16,
    ) -> Result<()> {
        use x11rb::protocol::xproto::ConnectionExt;
        if (width, height) == (self.width, self.height) {
            return Ok(());
        }
        let new = Self::new(c, root, self.depth, width, height)?;
        c.free_pixmap(self.drawable)?.check()?;
        *self = new;
        Ok(())
    }
    pub fn viewport(&self, width: u16, height: u16) -> Viewport {
        Viewport::fit(self.width, self.height, width, height)
    }
    pub fn present(
        &self,
        c: &x11rb::rust_connection::RustConnection,
        win: u32,
        gc: u32,
        window_width: u16,
        window_height: u16,
        background: u32,
    ) -> Result<()> {
        use x11rb::{
            connection::{Connection, RequestConnection},
            protocol::xproto::*,
        };
        let viewport = self.viewport(window_width, window_height);
        let ww = window_width.min(i16::MAX as u16);
        let wh = window_height.min(i16::MAX as u16);
        let x = viewport.x as u16;
        let y = viewport.y as u16;
        let right = x + viewport.width;
        let bottom = y + viewport.height;
        let margins = [
            Rectangle {
                x: 0,
                y: 0,
                width: ww,
                height: y,
            },
            Rectangle {
                x: 0,
                y: bottom as i16,
                width: ww,
                height: wh.saturating_sub(bottom),
            },
            Rectangle {
                x: 0,
                y: viewport.y,
                width: x,
                height: viewport.height,
            },
            Rectangle {
                x: right as i16,
                y: viewport.y,
                width: ww.saturating_sub(right),
                height: viewport.height,
            },
        ];
        c.change_gc(gc, &ChangeGCAux::new().foreground(background))?;
        let margins: Vec<_> = margins
            .into_iter()
            .filter(|r| r.width > 0 && r.height > 0)
            .collect();
        if !margins.is_empty() {
            c.poly_fill_rectangle(win, gc, &margins)?;
        }
        if viewport.width == self.width && viewport.height == self.height {
            c.copy_area(
                self.drawable,
                win,
                gc,
                0,
                0,
                viewport.x,
                viewport.y,
                self.width,
                self.height,
            )?;
            c.flush()?;
            return Ok(());
        }
        let format = c
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == self.depth)
            .ok_or("X11 pixmap format missing")?;
        let bpp = usize::from(format.bits_per_pixel);
        let pad = usize::from(format.scanline_pad);
        if !matches!(bpp, 8 | 16 | 24 | 32) || !matches!(pad, 8 | 16 | 32) {
            return Err("unsupported X11 image format".into());
        }
        let bytes = bpp / 8;
        let stride = |w: usize| ((w * bpp + pad - 1) / pad) * pad / 8;
        let source_stride = stride(self.width as usize);
        let dest_stride = stride(viewport.width as usize);
        let source = c
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.drawable,
                0,
                0,
                self.width,
                self.height,
                u32::MAX,
            )?
            .reply()?
            .data;
        if source.len() < source_stride * self.height as usize {
            return Err("short X11 image".into());
        }
        let batch_limit = c.maximum_request_bytes().saturating_sub(64).min(256 * 1024);
        let batch_rows = (batch_limit / dest_stride).max(1);
        if dest_stride > batch_limit {
            return Err("scaled X11 row exceeds request size".into());
        }
        let offsets: Vec<usize> = (0..viewport.width as usize)
            .map(|dx| dx * self.width as usize / viewport.width as usize * bytes)
            .collect();
        let mut batch = vec![0u8; batch_rows.min(viewport.height as usize) * dest_stride];
        let mut current = 0usize;
        while current < viewport.height as usize {
            let rows = batch_rows.min(viewport.height as usize - current);
            for row in 0..rows {
                let sy = (current + row) * self.height as usize / viewport.height as usize;
                let from = &source[sy * source_stride..(sy + 1) * source_stride];
                let to = &mut batch[row * dest_stride..(row + 1) * dest_stride];
                for (dx, &sx) in offsets.iter().enumerate() {
                    to[dx * bytes..(dx + 1) * bytes].copy_from_slice(&from[sx..sx + bytes]);
                }
            }
            c.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                viewport.width,
                rows as u16,
                viewport.x,
                viewport.y + current as i16,
                0,
                self.depth,
                &batch[..rows * dest_stride],
            )?;
            current += rows;
        }
        c.flush()?;
        Ok(())
    }
}

/// Advertise a real minimum usable size (ICCCM WM_NORMAL_HINTS / WM_SIZE_HINTS).
#[cfg(feature = "x11")]
pub fn set_minimum_size(
    c: &x11rb::rust_connection::RustConnection,
    win: u32,
    width: u16,
    height: u16,
) -> Result<()> {
    use x11rb::{protocol::xproto::*, wrapper::ConnectionExt as _};
    let normal = c.intern_atom(false, b"WM_NORMAL_HINTS")?.reply()?.atom;
    let size = c.intern_atom(false, b"WM_SIZE_HINTS")?.reply()?.atom;
    let mut hints = [0u32; 18];
    hints[0] = 1 << 4; // PMinSize
    hints[5] = u32::from(width);
    hints[6] = u32::from(height);
    c.change_property32(PropMode::REPLACE, win, normal, size, &hints)?
        .check()?;
    Ok(())
}

#[cfg(all(test, feature = "x11"))]
mod viewport_tests {
    use super::*;
    #[test]
    fn inverse_mapping_matches_pixels_and_ignores_letterbox() {
        for (w, h) in [(152, 221), (500, 520), (101, 111), (900, 600), (700, 200)] {
            let v = Viewport::fit(152, 221, w, h);
            assert!(v.width <= w && v.height <= h);
            assert_eq!(v.logical(v.x, v.y), Some((0, 0)));
            assert_eq!(v.logical(v.x - 1, v.y), None);
            assert_eq!(v.logical(v.x + v.width as i16, v.y), None);
            for y in 0..v.height {
                for x in 0..v.width {
                    assert_eq!(
                        v.logical(v.x + x as i16, v.y + y as i16),
                        Some((
                            (u32::from(x) * 152 / u32::from(v.width)) as i16,
                            (u32::from(y) * 221 / u32::from(v.height)) as i16
                        ))
                    );
                }
            }
        }
    }
}
