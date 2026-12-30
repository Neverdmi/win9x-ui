use std::{
    cell::RefCell,
    ffi::{c_char, c_void},
    sync::Mutex,
};
use win31_linux::win16_frame::*;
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
        let Some(idx) = (0..4).rev().find(|&i| sx >= glyph_offsets(&self.theme)[i]) else {
            self.failed = true;
            return false;
        };
        let start = sx - glyph_offsets(&self.theme)[idx];
        let b = self
            .theme
            .glyph_bitmap(idx)
            .expect("validated four-glyph atlas");
        if start < 0 || sy < 0 || start + w > b.width as i32 || sy + h > b.height as i32 {
            self.failed = true;
            return false;
        }
        for yy in 0..h {
            for xx in 0..w {
                let dx = x + xx;
                let dy = y + yy;
                if dx >= 0 && dy >= 0 && dx < self.img.width as i32 && dy < self.img.height as i32 {
                    self.img.pixels[dy as usize * self.img.width as usize + dx as usize] =
                        b.pixels[((sy + yy) as usize * b.width as usize) + (start + xx) as usize];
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
            glyph_offsets(theme)[0],
            glyph_offsets(theme)[1],
            glyph_offsets(theme)[2],
            glyph_offsets(theme)[3],
            theme
                .glyph_bitmap(1)
                .expect("validated four-glyph atlas")
                .width as i32,
            theme
                .glyph_bitmap(2)
                .expect("validated four-glyph atlas")
                .width as i32,
            theme
                .glyph_bitmap(3)
                .expect("validated four-glyph atlas")
                .width as i32,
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
            "original draw requested unsupported operation or failed to restore selection".into(),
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
extern "C" fn win16_frame_host_window_text(_h: *mut c_void, dst: *mut c_char, count: i32) -> i32 {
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

fn xrgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
fn glyph_offsets(theme: &FrameTheme) -> [i32; 4] {
    let mut offsets = [0; 4];
    for i in 1..4 {
        offsets[i] = offsets[i - 1]
            + theme
                .glyph_bitmap(i - 1)
                .expect("validated four-glyph atlas")
                .width as i32;
    }
    offsets
}
