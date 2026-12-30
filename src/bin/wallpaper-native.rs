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
            680,
            500,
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
    fn draw(&self, c: &Catalog, selection: usize, tile: bool, offset: usize) -> R<()> {
        self.fill(0, 0, 680, 500, 0xc0c0c0)?;
        self.fill(4, 4, 176, 450, 0xffffff)?;
        for (i, w) in c.items.iter().enumerate().skip(offset).take(30) {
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
        let preview = c.preview(selection, 480, 410, tile)?;
        for y in (0..410usize).step_by(12) {
            let h = (410 - y).min(12);
            let mut bytes = Vec::new();
            for &p in &preview.pixels[y * 480..(y + h) * 480] {
                bytes.extend_from_slice(&p.to_le_bytes());
            }
            self.c
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.w,
                    self.gc,
                    480,
                    h as u16,
                    190,
                    4 + y as i16,
                    0,
                    self.depth,
                    &bytes,
                )?
                .check()?;
        }
        self.fill(190, 424, 90, 25, if !tile { 0x808080 } else { 0xe0e0e0 })?;
        self.fill(285, 424, 90, 25, if tile { 0x808080 } else { 0xe0e0e0 })?;
        self.text(204, 441, "Center", if !tile { 0xffffff } else { 0 })?;
        self.text(313, 441, "Tile", if tile { 0xffffff } else { 0 })?;
        let w = &c.items[selection];
        self.text(
            190,
            466,
            &format!("{} - {}x{}", w.name, w.image.width, w.image.height),
            0,
        )?;
        self.text(190, 485, "Read-only preview; no desktop changes.", 0)?;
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
    if args.len() == 2 {
        for j in 0..c.items.len() {
            for tile in [true, false] {
                let img = c.preview(j, 480, 410, tile)?;
                if img.pixels.len() != 480 * 410 {
                    return Err("preview geometry".into());
                }
            }
        }
        d.draw(&c, 0, false, 0)?;
        d.draw(
            &c,
            c.items.len() - 1,
            true,
            c.items.len().saturating_sub(30),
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
    d.draw(&c, i, tile, offset)?;
    loop {
        match d.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => d.draw(&c, i, tile, offset)?,
            Event::ButtonPress(e) => {
                if e.event_x >= 4 && e.event_x < 180 && e.event_y >= 4 && e.event_y < 454 {
                    if e.detail == 4 {
                        offset = offset.saturating_sub(3)
                    } else if e.detail == 5 {
                        offset = (offset + 3).min(c.items.len().saturating_sub(30));
                    } else if e.detail == 1 {
                        i = (offset + ((e.event_y - 4) / 15) as usize).min(c.items.len() - 1);
                    }
                } else if e.detail == 1 && e.event_y >= 424 && e.event_y < 449 {
                    if (190..280).contains(&e.event_x) {
                        tile = false;
                    }
                    if (285..375).contains(&e.event_x) {
                        tile = true;
                    }
                }
                d.draw(&c, i, tile, offset)?;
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
                if i < offset {
                    offset = i;
                }
                if i >= offset + 30 {
                    offset = i - 29;
                }
                d.draw(&c, i, tile, offset)?;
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
