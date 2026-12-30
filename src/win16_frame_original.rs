//! Rust renderer for the classic window frame, using only resource palettes
//! and OEM caption glyphs. All geometry and raster operations are native Rust.
use win31_linux::win16_frame::*;

fn xrgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
fn inset(r: FrameRect, x: i32, y: i32) -> FrameRect {
    FrameRect::new(r.left + x, r.top + y, r.right - x, r.bottom - y)
}
struct Painter<'a> {
    theme: &'a FrameTheme,
    img: FrameImage,
}
impl Painter<'_> {
    fn fill(&mut self, r: FrameRect, color: usize) {
        let l = r.left.max(0).min(self.img.width as i32);
        let t = r.top.max(0).min(self.img.height as i32);
        let rr = r.right.max(l).min(self.img.width as i32);
        let b = r.bottom.max(t).min(self.img.height as i32);
        if l >= rr || t >= b {
            return;
        }
        let stride = self.img.width as usize;
        let rgb = xrgb(self.theme.colors[color]);
        for y in t..b {
            self.img.pixels[y as usize * stride + l as usize..y as usize * stride + rr as usize]
                .fill(rgb);
        }
        self.img.pattern_blits += 1;
    }
    fn ring(&mut self, r: FrameRect, x: i32, y: i32, color: usize) {
        self.fill(FrameRect::new(r.left, r.top, r.right, r.top + y), color);
        self.fill(
            FrameRect::new(r.left, r.bottom - y, r.right, r.bottom),
            color,
        );
        self.fill(
            FrameRect::new(r.left, r.top + y, r.left + x, r.bottom - y),
            color,
        );
        self.fill(
            FrameRect::new(r.right - x, r.top + y, r.right, r.bottom - y),
            color,
        );
    }
    fn glyph(&mut self, index: usize, x: i32, y: i32, width: i32) -> Result<(), String> {
        let asset = self
            .theme
            .glyph_bitmap(index)
            .ok_or("missing caption resource")?;
        if width <= 0 || width > asset.width as i32 {
            return Err("invalid caption resource width".into());
        }
        for yy in 0..asset.height as i32 {
            for xx in 0..width {
                let (dx, dy) = (x + xx, y + yy);
                if dx >= 0 && dy >= 0 && dx < self.img.width as i32 && dy < self.img.height as i32 {
                    self.img.pixels[dy as usize * self.img.width as usize + dx as usize] =
                        asset.pixels[yy as usize * asset.width as usize + xx as usize];
                }
            }
        }
        self.img.glyphs.push(GlyphRun {
            kind: [
                CaptionGlyph::SystemMenu,
                CaptionGlyph::Minimize,
                CaptionGlyph::Maximize,
                CaptionGlyph::Restore,
            ][index],
            rect: FrameRect::new(x, y, x + width, y + asset.height as i32),
        });
        self.img.bitmap_blits += 1;
        Ok(())
    }
    fn button(&mut self, b: PushButton) {
        let r = b.rect;
        let (x, y) = (self.theme.border_x, self.theme.border_y);
        // Rounded-by-one-pixel classic outline, with a separate default ring.
        self.fill(FrameRect::new(r.left + x, r.top, r.right - x, r.top + y), 6);
        self.fill(
            FrameRect::new(r.left + x, r.bottom - y, r.right - x, r.bottom),
            6,
        );
        self.fill(
            FrameRect::new(r.left, r.top + y, r.left + x, r.bottom - y),
            6,
        );
        self.fill(
            FrameRect::new(r.right - x, r.top + y, r.right, r.bottom - y),
            6,
        );
        let mut inner = inset(r, x, y);
        if b.default {
            self.ring(inner, x, y, 6);
            inner = inset(inner, x, y);
        }
        self.fill(inner, 15);
        if b.pressed {
            self.fill(
                FrameRect::new(inner.left, inner.top, inner.right, inner.top + y),
                16,
            );
            self.fill(
                FrameRect::new(inner.left, inner.top + y, inner.left + x, inner.bottom),
                16,
            );
        } else {
            self.fill(
                FrameRect::new(
                    inner.right - 2 * x,
                    inner.top + y,
                    inner.right,
                    inner.bottom,
                ),
                16,
            );
            self.fill(
                FrameRect::new(
                    inner.left + x,
                    inner.bottom - 2 * y,
                    inner.right,
                    inner.bottom,
                ),
                16,
            );
            self.fill(
                FrameRect::new(inner.right - x, inner.top, inner.right, inner.top + y),
                16,
            );
            self.fill(
                FrameRect::new(inner.left, inner.bottom - y, inner.left + x, inner.bottom),
                16,
            );
        }
    }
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
    if !(32..=4096).contains(&width)
        || !(32..=4096).contains(&height)
        || width
            .checked_mul(height)
            .is_none_or(|n| n > 16 * 1024 * 1024)
        || !(1..=8).contains(&theme.sizing_count)
        || !(1..=128).contains(&font.0)
        || !(1..=128).contains(&font.1)
        || !title.is_ascii()
        || title.contains('\0')
        || title.len() > 78
        || buttons.len() > 128
    {
        return Err("invalid bounded frame geometry/title/font".into());
    }
    let (bx, by) = (theme.border_x, theme.border_y);
    for b in buttons {
        let r = b.rect;
        if r.left < 0
            || r.top < 0
            || r.right > width as i32
            || r.bottom > height as i32
            || r.right - r.left < 8 * bx
            || r.bottom - r.top < 8 * by
        {
            return Err("button rectangle too small or outside frame".into());
        }
    }
    let total = FrameRect::new(0, 0, width as i32, height as i32);
    let mut p = Painter {
        theme,
        img: FrameImage {
            width,
            height,
            pixels: vec![xrgb(theme.colors[5]); width as usize * height as usize],
            text: vec![],
            glyphs: vec![],
            client_rect: total,
            caption_rect: None,
            pattern_blits: 0,
            bitmap_blits: 0,
            frame_fallbacks: 0,
        },
    };
    if style.minimized || !style.visible {
        return Ok(p.img);
    }
    let border = if style.modal_dialog {
        5
    } else if style.sizing_border {
        theme.sizing_count + 1
    } else {
        1
    };
    let inner = inset(total, bx * border, by * border);
    let (button_w, button_h) = theme.button_size();
    let (button_w, button_h) = (button_w as i32, button_h as i32);
    let caption_height = button_h.max(font.1 as i32);
    let mut client = inner;
    if style.caption {
        client.top += caption_height + by;
    }
    if client.left >= client.right || client.top >= client.bottom {
        return Err("frame has no usable client area".into());
    }
    p.img.client_rect = client;
    p.ring(total, bx, by, 6);
    if style.modal_dialog {
        p.ring(
            inset(total, bx, by),
            4 * bx,
            4 * by,
            if active { 2 } else { 3 },
        );
    } else if style.sizing_border {
        let color = if active { 10 } else { 11 };
        p.ring(
            inset(total, bx, by),
            (border - 2) * bx,
            (border - 2) * by,
            color,
        );
        p.ring(
            inset(total, (border - 1) * bx, (border - 1) * by),
            bx,
            by,
            6,
        );
        // The corner dividers in a sizing border align with the caption
        // controls, providing the familiar corner resize affordance.
        for x in [inner.left + button_w, inner.right - button_w - bx] {
            p.fill(FrameRect::new(x, by, x + bx, inner.top - by), 6);
            p.fill(
                FrameRect::new(x, inner.bottom + by, x + bx, total.bottom - by),
                6,
            );
        }
        for y in [
            inner.top + caption_height,
            total.bottom - inner.top - caption_height - by,
        ] {
            p.fill(FrameRect::new(bx, y, inner.left - bx, y + by), 6);
            p.fill(
                FrameRect::new(inner.right + bx, y, total.right - bx, y + by),
                6,
            );
        }
    }
    if style.caption {
        let mut left = inner.left;
        let mut right = inner.right;
        if style.modal_dialog {
            // Modal captions are inset by a one-pixel white separator.
            p.fill(
                FrameRect::new(inner.left, inner.top - by, inner.right, inner.top),
                5,
            );
            p.fill(
                FrameRect::new(
                    inner.right - bx,
                    inner.top,
                    inner.right,
                    inner.top + caption_height,
                ),
                5,
            );
            right -= bx;
        }
        let y = inner.top + (caption_height - button_h) / 2;
        if style.sysmenu {
            let offset = if style.modal_dialog { bx } else { 0 };
            p.glyph(0, left + offset, y, button_w)?;
            left += button_w + bx + offset;
        }
        let mut glyphs = Vec::new();
        if style.maximize_button {
            let index = if style.maximized { 3 } else { 2 };
            let w = theme.glyph_bitmap(index).ok_or("maximize resource")?.width as i32;
            right -= w;
            if right < left {
                return Err("caption too narrow for controls".into());
            }
            glyphs.push((index, right, w));
        }
        if style.minimize_button {
            let w = theme.glyph_bitmap(1).ok_or("minimize resource")?.width as i32;
            right -= w;
            if right < left {
                return Err("caption too narrow for controls".into());
            }
            glyphs.push((1, right, w));
        }
        for (idx, x, w) in glyphs.into_iter().rev() {
            p.glyph(idx, x, y, w)?;
        }
        let caption = FrameRect::new(left, inner.top, right, inner.top + caption_height);
        p.img.caption_rect = Some(caption);
        p.fill(caption, if active { 2 } else { 3 });
        if style.sysmenu {
            p.fill(
                FrameRect::new(left - bx, inner.top, left, inner.top + caption_height),
                6,
            );
        }
        let (l, r) = if style.modal_dialog {
            (inner.left + bx, inner.right - bx)
        } else {
            (total.left, total.right)
        };
        p.fill(
            FrameRect::new(l, inner.top + caption_height, r, client.top),
            6,
        );
        let measured = title.len() as i32 * font.0 as i32;
        if !title.is_empty() && caption.right > caption.left {
            let avail = caption.right - caption.left;
            let x = caption.left + ((avail - measured) / 2).max(bx);
            let y = caption.top + ((caption_height - font.1 as i32 + 1) / 2).max(0);
            let clip = FrameRect::new(
                (x - bx).max(caption.left),
                caption.top,
                (x + measured + 2 * bx).min(caption.right),
                caption.bottom,
            );
            p.img.text.push(TextRun {
                x,
                y,
                clip,
                color: xrgb(theme.colors[if active { 9 } else { 8 }]),
                text: title.into(),
            });
        }
    }
    for &b in buttons {
        p.button(b);
    }
    Ok(p.img)
}
