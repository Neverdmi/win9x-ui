use std::error::Error;
use win31_linux::wallpaper::Catalog;
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT,
};
type R<T> = Result<T, Box<dyn Error>>;
const DEFAULT_SIZE: (u16, u16) = (680, 500);
const MIN_SIZE: (u32, u32) = (400, 260);
const MAX_SIZE: (u32, u32) = (2248, 2138);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    width: u16,
    height: u16,
}
impl Layout {
    fn new(width: u16, height: u16) -> Self {
        Self {
            width: width.clamp(1, MAX_SIZE.0 as u16),
            height: height.clamp(1, MAX_SIZE.1 as u16),
        }
    }
    fn list_height(self) -> u16 {
        self.height.saturating_sub(50).max(1)
    }
    fn rows(self) -> usize {
        usize::from(self.list_height() / 15).max(1)
    }
    fn preview(self) -> (u16, u16) {
        (
            self.width.saturating_sub(200).max(1),
            self.height.saturating_sub(90).max(1),
        )
    }
    fn buttons_y(self) -> i16 {
        self.height.saturating_sub(76) as i16
    }
    fn in_list(self, x: i16, y: i16) -> bool {
        (4..180).contains(&x) && y >= 4 && i32::from(y) < 4 + i32::from(self.list_height())
    }
    fn ensure_visible(self, selection: usize, offset: usize, len: usize) -> usize {
        let rows = self.rows();
        let offset = offset.min(len.saturating_sub(rows));
        if selection < offset {
            selection
        } else if selection >= offset + rows {
            selection + 1 - rows
        } else {
            offset
        }
    }
}
struct Display {
    c: RustConnection,
    w: u32,
    gc: u32,
    depth: u8,
    protocols: u32,
    delete: u32,
}
impl Display {
    fn new() -> R<Self> {
        let (c, n) = x11rb::connect(None)?;
        let s = &c.setup().roots[n];
        let root = s.root;
        let depth = s.root_depth;
        let w = c.generate_id()?;
        if !c
            .setup()
            .pixmap_formats
            .iter()
            .any(|f| f.depth == depth && f.bits_per_pixel == 32)
            || c.setup().image_byte_order != ImageOrder::LSB_FIRST
        {
            return Err("unsupported X11 raster packing".into());
        }
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            w,
            root,
            0,
            0,
            DEFAULT_SIZE.0,
            DEFAULT_SIZE.1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(0xc0c0c0)
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::BUTTON_PRESS
                        | EventMask::KEY_PRESS
                        | EventMask::STRUCTURE_NOTIFY,
                ),
        )?
        .check()?;
        let protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        c.change_property32(PropMode::REPLACE, w, protocols, AtomEnum::ATOM, &[delete])?
            .check()?;
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Windows 3.1 Wallpaper Preview",
        )?
        .check()?;
        let mut hints = [0u32; 18];
        hints[0] = (1 << 4) | (1 << 5);
        hints[5] = MIN_SIZE.0;
        hints[6] = MIN_SIZE.1;
        hints[7] = MAX_SIZE.0;
        hints[8] = MAX_SIZE.1;
        c.change_property32(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            &hints,
        )?
        .check()?;
        let font = c.generate_id()?;
        c.open_font(font, b"fixed")?.check()?;
        let gc = c.generate_id()?;
        c.create_gc(gc, w, &CreateGCAux::new().font(font).foreground(0))?
            .check()?;
        c.close_font(font)?.check()?;
        c.map_window(w)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            w,
            gc,
            depth,
            protocols,
            delete,
        })
    }
    fn fill(&self, x: i16, y: i16, w: u16, h: u16, color: u32) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x,
                    y,
                    width: w,
                    height: h,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, color: u32) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))?
            .check()?;
        let mut v = vec![s.len().min(254) as u8, 0];
        v.extend_from_slice(&s.as_bytes()[..s.len().min(254)]);
        self.c.poly_text8(self.w, self.gc, x, y, &v)?.check()?;
        Ok(())
    }
    fn draw(
        &self,
        c: &Catalog,
        selection: usize,
        tile: bool,
        offset: usize,
        layout: Layout,
    ) -> R<()> {
        self.fill(0, 0, layout.width, layout.height, 0xc0c0c0)?;
        self.fill(4, 4, 176, layout.list_height(), 0xffffff)?;
        for (i, w) in c.items.iter().enumerate().skip(offset).take(layout.rows()) {
            let y = 4 + (i - offset) as i16 * 15;
            if i == selection {
                self.fill(4, y, 176, 15, 0x000080)?;
            }
            self.text(
                9,
                y + 11,
                &w.name,
                if i == selection { 0xffffff } else { 0 },
            )?;
        }
        let (pw, ph) = layout.preview();
        let preview = c.preview(selection, u32::from(pw), u32::from(ph), tile)?;
        let (w, h) = (usize::from(pw), usize::from(ph));
        for y in (0..h).step_by(12) {
            let rows = (h - y).min(12);
            let mut bytes = Vec::with_capacity(w * rows * 4);
            for &p in &preview.pixels[y * w..(y + rows) * w] {
                bytes.extend_from_slice(&p.to_le_bytes());
            }
            self.c
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.w,
                    self.gc,
                    pw,
                    rows as u16,
                    190,
                    4 + y as i16,
                    0,
                    self.depth,
                    &bytes,
                )?
                .check()?;
        }
        let by = layout.buttons_y();
        self.fill(190, by, 90, 25, if !tile { 0x808080 } else { 0xe0e0e0 })?;
        self.fill(285, by, 90, 25, if tile { 0x808080 } else { 0xe0e0e0 })?;
        self.text(204, by + 17, "Center", if !tile { 0xffffff } else { 0 })?;
        self.text(313, by + 17, "Tile", if tile { 0xffffff } else { 0 })?;
        let w = &c.items[selection];
        self.text(
            190,
            layout.height.saturating_sub(34) as i16,
            &format!("{} - {}x{}", w.name, w.image.width, w.image.height),
            0,
        )?;
        self.text(
            190,
            layout.height.saturating_sub(15) as i16,
            "Read-only preview; no desktop changes.",
            0,
        )?;
        self.c.flush()?;
        Ok(())
    }
    fn close(&self) -> R<()> {
        self.c.destroy_window(self.w)?.check()?;
        self.c.flush()?;
        Ok(())
    }
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || args.len() > 2 || (args.len() == 2 && args[1] != "--smoke") {
        return Err("usage: wallpaper-native WALLPAPE_DIRECTORY [--smoke]".into());
    }
    let c = Catalog::load(&args[0])?;
    let d = Display::new()?;
    let mut i = 0;
    let mut tile = false;
    let mut offset = 0;
    let mut layout = Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    if args.len() == 2 {
        for j in 0..c.items.len() {
            for tile in [true, false] {
                let img = c.preview(j, 480, 410, tile)?;
                if img.pixels.len() != 480 * 410 {
                    return Err("preview geometry".into());
                }
            }
        }
        d.draw(&c, 0, false, 0, layout)?;
        d.draw(
            &c,
            c.items.len() - 1,
            true,
            c.items.len().saturating_sub(layout.rows()),
            layout,
        )?;
        let geo = d.c.get_geometry(d.w)?.reply()?;
        println!(
            "WALLPAPER_NATIVE_X11_PASS original_bitmaps={} center+tile previews={} geometry={}x{}",
            c.items.len(),
            2 * c.items.len(),
            geo.width,
            geo.height
        );
        return d.close();
    }
    d.draw(&c, i, tile, offset, layout)?;
    loop {
        match d.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => d.draw(&c, i, tile, offset, layout)?,
            Event::ConfigureNotify(e) if e.window == d.w => {
                let next = Layout::new(e.width, e.height);
                if layout != next {
                    layout = next;
                    offset = layout.ensure_visible(i, offset, c.items.len());
                    d.draw(&c, i, tile, offset, layout)?;
                }
            }
            Event::ButtonPress(e) => {
                if layout.in_list(e.event_x, e.event_y) {
                    if e.detail == 4 {
                        offset = offset.saturating_sub(3)
                    } else if e.detail == 5 {
                        offset = (offset + 3).min(c.items.len().saturating_sub(layout.rows()));
                    } else if e.detail == 1 {
                        let row = ((e.event_y - 4) / 15) as usize;
                        if row < layout.rows() && offset + row < c.items.len() {
                            i = offset + row;
                        }
                    }
                } else if e.detail == 1
                    && e.event_y >= layout.buttons_y()
                    && e.event_y < layout.buttons_y() + 25
                {
                    if (190..280).contains(&e.event_x) {
                        tile = false;
                    }
                    if (285..375).contains(&e.event_x) {
                        tile = true;
                    }
                }
                d.draw(&c, i, tile, offset, layout)?;
                println!("WALLPAPER_PREVIEW {} tile={tile}", c.items[i].name);
            }
            Event::KeyPress(e) => {
                let v = d.c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                if v.contains(&0xff1b) {
                    break;
                }
                if v.contains(&0xff52) {
                    i = i.saturating_sub(1);
                }
                if v.contains(&0xff54) {
                    i = (i + 1).min(c.items.len() - 1);
                }
                offset = layout.ensure_visible(i, offset, c.items.len());
                d.draw(&c, i, tile, offset, layout)?;
            }
            Event::ClientMessage(e)
                if e.type_ == d.protocols && e.data.as_data32()[0] == d.delete =>
            {
                break
            }
            Event::DestroyNotify(e) if e.window == d.w => return Ok(()),
            _ => {}
        }
    }
    d.close()
}
