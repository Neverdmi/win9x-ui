//! Original wallpaper resources are data assets, not a standalone Win31 app.
//! This read-only native preview never changes the host desktop setting.
use crate::win16_frame::{self, Bitmap};
use std::{fs, path::Path};
fn u16le(b: &[u8], o: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        b.get(o..o + 2).ok_or("short BMP")?.try_into().unwrap(),
    ))
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        b.get(o..o + 4).ok_or("short BMP")?.try_into().unwrap(),
    ))
}
fn decode(b: &[u8]) -> Result<Bitmap, String> {
    if let Ok(v) = win16_frame::read_bitmap(b) {
        return Ok(v);
    }
    if b.get(..2) != Some(b"BM")
        || b.len() > 8 * 1024 * 1024
        || u32le(b, 14)? != 40
        || u16le(b, 26)? != 1
        || u16le(b, 28)? != 8
        || u32le(b, 30)? != 0
    {
        return Err("unsupported wallpaper bitmap format".into());
    }
    let offset = u32le(b, 10)? as usize;
    let w = u32le(b, 18)?;
    let sh = u32le(b, 22)? as i32;
    let h = sh.unsigned_abs();
    if w == 0 || h == 0 || w > 2048 || h > 2048 {
        return Err("wallpaper dimensions".into());
    }
    let colors = u32le(b, 46)? as usize;
    let n = if colors == 0 { 256 } else { colors };
    if n > 256 || 54 + 4 * n > offset {
        return Err("palette bounds".into());
    }
    let mut palette = Vec::new();
    for i in 0..n {
        let p = 54 + 4 * i;
        let c = b.get(p..p + 3).ok_or("palette truncated")?;
        palette.push(u32::from(c[0]) | u32::from(c[1]) << 8 | u32::from(c[2]) << 16);
    }
    let stride = (w as usize).div_ceil(4) * 4;
    let data = b
        .get(offset..offset + stride * h as usize)
        .ok_or("raster truncated")?;
    let mut pixels = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h as usize {
        let sy = if sh < 0 { y } else { h as usize - 1 - y };
        for &i in &data[sy * stride..sy * stride + w as usize] {
            pixels.push(*palette.get(i as usize).ok_or("invalid palette index")?);
        }
    }
    Ok(Bitmap {
        width: w,
        height: h,
        pixels,
    })
}
pub struct Wallpaper {
    pub name: String,
    pub image: Bitmap,
}
pub struct Catalog {
    pub items: Vec<Wallpaper>,
}
impl Catalog {
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, String> {
        let mut items = Vec::new();
        for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            if !e.file_type().map_err(|e| e.to_string())?.is_file()
                || !p
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("bmp"))
            {
                continue;
            }
            if items.len() >= 128 {
                return Err("wallpaper count limit".into());
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let image = decode(&fs::read(&p).map_err(|e| e.to_string())?)
                .map_err(|e| format!("{name}: {e}"))?;
            items.push(Wallpaper { name, image });
        }
        items.sort_by_key(|v| v.name.to_ascii_lowercase());
        if items.is_empty() {
            return Err("no wallpaper assets found".into());
        }
        Ok(Self { items })
    }
    pub fn preview(&self, index: usize, w: u32, h: u32, tile: bool) -> Result<Bitmap, String> {
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return Err("preview size".into());
        }
        let img = &self.items.get(index).ok_or("wallpaper index")?.image;
        let mut pixels = vec![0x008080; w as usize * h as usize];
        if tile {
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let sx = x % img.width as usize;
                    let sy = y % img.height as usize;
                    pixels[y * w as usize + x] = img.pixels[sy * img.width as usize + sx];
                }
            }
        } else {
            // Center original dimensions; if too large, reduce proportionally.
            let (dw, dh) = if img.width <= w && img.height <= h {
                (img.width, img.height)
            } else if u64::from(img.width) * u64::from(h) > u64::from(img.height) * u64::from(w) {
                (w, (img.height * w / img.width).max(1))
            } else {
                ((img.width * h / img.height).max(1), h)
            };
            let ox = (w - dw) / 2;
            let oy = (h - dh) / 2;
            for y in 0..dh {
                for x in 0..dw {
                    let sx = x * img.width / dw;
                    let sy = y * img.height / dh;
                    pixels[((y + oy) * w + x + ox) as usize] =
                        img.pixels[(sy * img.width + sx) as usize];
                }
            }
        }
        Ok(Bitmap {
            width: w,
            height: h,
            pixels,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_center_tile() {
        let c = Catalog {
            items: vec![Wallpaper {
                name: "fixture".into(),
                image: Bitmap {
                    width: 2,
                    height: 2,
                    pixels: vec![1, 2, 3, 4],
                },
            }],
        };
        let tile = c.preview(0, 4, 4, true).unwrap();
        assert_eq!(
            tile.pixels,
            [1, 2, 1, 2, 3, 4, 3, 4, 1, 2, 1, 2, 3, 4, 3, 4]
        );
        let center = c.preview(0, 4, 4, false).unwrap();
        assert_eq!(center.pixels[5], 1);
        assert_eq!(center.pixels[10], 4);
        assert_eq!(center.pixels[0], 0x008080);
    }
}
