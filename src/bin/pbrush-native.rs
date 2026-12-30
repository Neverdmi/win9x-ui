#[path = "../pbrush.rs"]
mod pbrush;
use pbrush::{original, Bitmap, Editor, PaintResources, Point, ToolKind};
use std::{error::Error, path::PathBuf};
use win31_linux::model::{Action, Rect, State};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT,
};
type R<T> = Result<T, Box<dyn Error>>;
const CW: u32 = 620;
const CH: u32 = 350;
const CX: i16 = 68;
const CY: i16 = 30;
const TX: i16 = 4;
const TY: i16 = 30;
const PY: i16 = 390;
const CELL: i16 = 28;
struct Display {
    c: RustConnection,
    w: u32,
    gc: u32,
    depth: u8,
    delete: u32,
    protocols: u32,
}
impl Display {
    fn new() -> R<Self> {
        let (c, n) = x11rb::connect(None)?;
        let s = &c.setup().roots[n];
        let root = s.root;
        let depth = s.root_depth;
        if depth != 24 && depth != 32 {
            return Err("Paintbrush needs 24/32-bit X11 raster".into());
        }
        let format = c
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == depth)
            .ok_or("X11 raster format")?;
        if format.bits_per_pixel != 32 || c.setup().image_byte_order != ImageOrder::LSB_FIRST {
            return Err("unsupported X11 pixel packing".into());
        }
        let w = c.generate_id()?;
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            w,
            root,
            0,
            0,
            700,
            465,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(0xc0c0c0)
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE
                        | EventMask::POINTER_MOTION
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
            b"Paintbrush - (Untitled)",
        )?
        .check()?;
        let font = c.generate_id()?;
        c.open_font(font, b"fixed")?.check()?;
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            w,
            &CreateGCAux::new()
                .foreground(0)
                .background(0xffffff)
                .font(font),
        )?
        .check()?;
        c.close_font(font)?.check()?;
        c.map_window(w)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            w,
            gc,
            depth,
            delete,
            protocols,
        })
    }
    fn color(&self, p: u32) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?
            .check()?;
        Ok(())
    }
    fn fill(&self, x: i16, y: i16, w: u16, h: u16, p: u32) -> R<()> {
        self.color(p)?;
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
    fn outline(&self, r: Rect, p: u32) -> R<()> {
        self.color(p)?;
        self.c
            .poly_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.w,
                    height: r.h,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, p: u32) -> R<()> {
        self.color(p)?;
        let bytes: Vec<u8> = s
            .chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .take(254)
            .collect();
        let mut item = vec![bytes.len() as u8, 0];
        item.extend(bytes);
        self.c.poly_text8(self.w, self.gc, x, y, &item)?.check()?;
        Ok(())
    }
    fn image(&self, x: i16, y: i16, b: &Bitmap) -> R<()> {
        let w = b.width as usize;
        let h = b.height as usize;
        for row in (0..h).step_by(12) {
            let rows = (h - row).min(12);
            let mut bytes = Vec::with_capacity(w * rows * 4);
            for &px in &b.pixels[row * w..(row + rows) * w] {
                bytes.extend_from_slice(&px.to_le_bytes());
            }
            self.c
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.w,
                    self.gc,
                    w as u16,
                    rows as u16,
                    x,
                    y + row as i16,
                    0,
                    self.depth,
                    &bytes,
                )?
                .check()?;
        }
        Ok(())
    }
    fn draw(
        &self,
        e: &Editor,
        r: &PaintResources,
        tool: usize,
        menu: &State,
        show_tools: bool,
        show_palette: bool,
        status: &str,
    ) -> R<()> {
        self.fill(0, 0, 700, 465, 0xc0c0c0)?;
        self.image(CX, CY, &e.canvas)?;
        self.outline(
            Rect {
                x: CX - 1,
                y: CY - 1,
                w: CW as u16 + 1,
                h: CH as u16 + 1,
            },
            0,
        )?;
        if show_tools {
            let toolbar = original::highlight(&r.toolbar, tool)?;
            self.image(TX, TY, &toolbar)?;
            let w = toolbar.width as i16;
            let h = toolbar.height as i16;
            for i in 0..9 {
                self.fill(TX, TY + i * h / 9, w as u16, 1, 0)?;
            }
            self.fill(TX + w / 2, TY, 1, h as u16, 0)?;
            self.outline(
                Rect {
                    x: TX,
                    y: TY,
                    w: w as u16 - 1,
                    h: h as u16 - 1,
                },
                0,
            )?;
            for i in 0..4 {
                let thick = 1u16 << i;
                let y = TY + h + 6 + i as i16 * 11;
                self.fill(
                    TX,
                    y,
                    toolbar.width as u16,
                    10,
                    if e.thickness == thick {
                        0x808080
                    } else {
                        0xd8d8d8
                    },
                )?;
                self.fill(
                    TX + 4,
                    y + 5 - thick as i16 / 2,
                    toolbar.width as u16 - 8,
                    thick,
                    0,
                )?;
            }
        }
        if show_palette {
            for i in 0..28 {
                let x = CX + (i / 2) as i16 * CELL;
                let y = PY + (i % 2) as i16 * CELL;
                self.fill(x, y, CELL as u16, CELL as u16, r.color(i).unwrap())?;
                self.outline(
                    Rect {
                        x,
                        y,
                        w: CELL as u16 - 1,
                        h: CELL as u16 - 1,
                    },
                    if e.foreground == i {
                        0x202020
                    } else {
                        0x808080
                    },
                )?;
            }
            self.fill(478, PY, 32, 32, r.color(e.background).unwrap())?;
            self.fill(470, PY, 25, 25, r.color(e.foreground).unwrap())?;
        }
        self.text(4, 459, status, 0)?;
        self.fill(0, 0, 700, 26, 0xd8d8d8)?;
        for row in menu.bars() {
            self.outline(row.area, 0x707070)?;
            self.text(row.area.x + 7, row.area.y + 17, &row.label, 0)?;
        }
        for panel in menu.panels() {
            for row in panel {
                self.fill(row.area.x, row.area.y, row.area.w, row.area.h, 0xe0e0e0)?;
                self.outline(row.area, 0x707070)?;
                if row.separator {
                    self.fill(
                        row.area.x + 4,
                        row.area.y + 3,
                        row.area.w.saturating_sub(8),
                        1,
                        0x808080,
                    )?;
                } else {
                    self.text(
                        row.area.x + 6,
                        row.area.y + 16,
                        &row.label,
                        if row.enabled { 0 } else { 0x808080 },
                    )?;
                }
            }
        }
        self.c.flush()?;
        Ok(())
    }
    fn keysym(&self, key: u8) -> R<Vec<u32>> {
        Ok(self.c.get_keyboard_mapping(key, 1)?.reply()?.keysyms)
    }
    fn close(&self) -> R<()> {
        self.c.destroy_window(self.w)?.check()?;
        self.c.flush()?;
        Ok(())
    }
}
fn point(x: i16, y: i16) -> Option<Point> {
    let (x, y) = (x - CX, y - CY);
    if x >= 0 && y >= 0 && x < CW as i16 && y < CH as i16 {
        Some(Point {
            x: i32::from(x),
            y: i32::from(y),
        })
    } else {
        None
    }
}
fn smoke(r: &PaintResources, e: &mut Editor) -> R<()> {
    let p = |x, y| Point { x, y };
    let tool = |kind| r.id(kind).unwrap();
    let mut n = 0;
    e.foreground = 4;
    for (kind, a, b, inside) in [
        (ToolKind::Line, p(12, 12), p(42, 20), Some(p(20, 12))), // Shift forces horizontal
        (ToolKind::Rectangle, p(50, 50), p(25, 25), None),
        (
            ToolKind::FillRectangle,
            p(70, 20),
            p(120, 60),
            Some(p(90, 40)),
        ),
        (ToolKind::Oval, p(130, 20), p(170, 60), None),
        (ToolKind::FillOval, p(180, 20), p(220, 60), Some(p(200, 40))),
        (ToolKind::RoundRectangle, p(230, 20), p(270, 60), None),
        (
            ToolKind::FillRoundRectangle,
            p(280, 20),
            p(330, 70),
            Some(p(300, 45)),
        ),
        (ToolKind::Brush, p(340, 20), p(365, 45), Some(p(340, 20))),
    ] {
        if !original::draw(e, r, tool(kind), &[a, b], kind == ToolKind::Line, false)? {
            return Err(format!("no draw for {kind:?}").into());
        }
        if let Some(p) = inside {
            if e.pixel(p) != r.color(4) {
                return Err(format!("pixel mismatch {kind:?} {p:?}").into());
            }
        }
        n += 1;
    }
    let before = e.canvas.pixels.clone();
    if original::draw(
        e,
        r,
        tool(ToolKind::Line),
        &[p(10, 100), p(90, 100)],
        false,
        true,
    )? || e.canvas.pixels != before
    {
        return Err("cancel changed canvas".into());
    }
    e.foreground = 12;
    if !original::draw(e, r, tool(ToolKind::Flood), &[p(100, 40)], false, false)?
        || e.pixel(p(100, 40)) != r.color(12)
    {
        return Err("original fill failed".into());
    }
    if !e.undo() || e.canvas.pixels != before {
        return Err("undo failed".into());
    }
    e.thickness = 2;
    if !original::draw(
        e,
        r,
        tool(ToolKind::Erase),
        &[p(84, 35), p(96, 46)],
        false,
        false,
    )? || e.pixel(p(88, 39)) != r.color(e.background)
    {
        return Err("eraser failed".into());
    }
    let toolbar = original::highlight(&r.toolbar, tool(ToolKind::Oval))?;
    if toolbar.pixels == r.toolbar.pixels {
        return Err("original toolbar selection failed".into());
    }
    println!("PBRUSH_ORIGINAL_DRAW_PASS shape/stroke={n} flood/undo/erase/cancel and original toolbar highlight");
    Ok(())
}
fn main() -> R<()> {
    let mut a = std::env::args().skip(1);
    let root = a
        .next()
        .ok_or("usage: pbrush-native PBRUSH_SOURCE [--smoke | --scratch-out PATH]")?;
    let option = a.next();
    let smoke_mode = option.as_deref() == Some("--smoke");
    let out = if option.as_deref() == Some("--scratch-out") {
        Some(PathBuf::from(a.next().ok_or("scratch output path")?))
    } else {
        None
    };
    if (!smoke_mode && out.is_none() && option.is_some()) || a.next().is_some() {
        return Err("invalid arguments".into());
    }
    let resources = PaintResources::load(root)?;
    let mut editor = Editor::new(CW, CH)?;
    let d = Display::new()?;
    let mut tool = resources.id(ToolKind::Brush).unwrap();
    let mut menu = State::new(resources.menu_for_editor(false));
    let mut points = Vec::new();
    let mut show_tools = true;
    let mut show_palette = true;
    let mut status = String::from("Paintbrush - scratch canvas");
    if smoke_mode {
        smoke(&resources, &mut editor)?;
        menu = State::new(resources.menu_for_editor(true));
        d.draw(
            &editor,
            &resources,
            tool,
            &menu,
            show_tools,
            show_palette,
            &status,
        )?;
        let g = d.c.get_geometry(d.w)?.reply()?;
        println!(
            "PBRUSH_NATIVE_X11_SMOKE_OK window={}x{} tools={} colors=28",
            g.width,
            g.height,
            resources.tools.iter().flatten().count()
        );
        return d.close();
    }
    d.draw(
        &editor,
        &resources,
        tool,
        &menu,
        show_tools,
        show_palette,
        &status,
    )?;
    loop {
        match d.c.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => d.draw(
                &editor,
                &resources,
                tool,
                &menu,
                show_tools,
                show_palette,
                &status,
            )?,
            Event::ButtonPress(e) if e.detail == 1 || e.detail == 3 => {
                let (x, y) = (e.event_x, e.event_y);
                if e.detail == 3 && !points.is_empty() {
                    points.clear();
                    status = "Cancelled".into();
                } else if y < 26 || menu.is_open() {
                    match menu.click(x, y) {
                        Action::Command(cmd) => match cmd.as_str() {
                            "FILEexit" => break,
                            "FILEnew" => {
                                editor.clear();
                                status = "New scratch image".into();
                            }
                            "EDITundo" => {
                                editor.undo();
                                status = "Undo".into();
                            }
                            "WINDOWtool" => show_tools = !show_tools,
                            "WINDOWpalette" => show_palette = !show_palette,
                            _ => {}
                        },
                        _ => {}
                    };
                    if !menu.is_open() {
                        menu = State::new(resources.menu_for_editor(editor.undo_available()));
                    }
                } else if show_tools
                    && x >= TX
                    && x < TX + resources.toolbar.width as i16
                    && y >= TY
                    && y < TY + resources.toolbar.height as i16
                {
                    let row = ((y - TY) as u32 * 9 / resources.toolbar.height) as usize;
                    let col = usize::from(x >= TX + resources.toolbar.width as i16 / 2);
                    let candidate = row * 2 + col;
                    if resources.tools.get(candidate).and_then(|v| *v).is_some() {
                        tool = candidate;
                        status = format!("Original tool {tool}");
                    } else {
                        status = format!("Tool {candidate} not ported yet");
                    }
                } else if show_tools
                    && x >= TX
                    && x < TX + resources.toolbar.width as i16
                    && y >= TY + resources.toolbar.height as i16 + 6
                    && y < TY + resources.toolbar.height as i16 + 50
                {
                    editor.thickness =
                        1u16 << ((y - TY - resources.toolbar.height as i16 - 6) / 11).min(3);
                    status = format!("Line size {}", editor.thickness);
                } else if show_palette
                    && x >= CX
                    && x < CX + 14 * CELL
                    && y >= PY
                    && y < PY + 2 * CELL
                {
                    let idx = ((x - CX) / CELL * 2 + (y - PY) / CELL) as usize;
                    if e.detail == 1 {
                        editor.foreground = idx
                    } else {
                        editor.background = idx
                    }
                } else if e.detail == 1 {
                    if let Some(p) = point(x, y) {
                        points = vec![p];
                    }
                }
                d.draw(
                    &editor,
                    &resources,
                    tool,
                    &menu,
                    show_tools,
                    show_palette,
                    &status,
                )?;
            }
            Event::MotionNotify(e) if !points.is_empty() => {
                if points.len() < 4095 {
                    if let Some(p) = point(e.event_x, e.event_y) {
                        if points.last() != Some(&p) {
                            points.push(p);
                        }
                    }
                }
            }
            Event::ButtonRelease(e) if e.detail == 1 && !points.is_empty() => {
                if let Some(p) = point(e.event_x, e.event_y) {
                    points.push(p);
                }
                let shift = e.state.contains(KeyButMask::SHIFT);
                match original::draw(&mut editor, &resources, tool, &points, shift, false) {
                    Ok(true) => {
                        status = format!(
                            "Original draw tool {tool}, updated regions {}",
                            editor.dirty.len()
                        );
                        println!("PBRUSH_DRAW tool={tool} operation={}", editor.operations);
                    }
                    Ok(false) => {}
                    Err(err) => status = err,
                }
                points.clear();
                menu = State::new(resources.menu_for_editor(editor.undo_available()));
                d.draw(
                    &editor,
                    &resources,
                    tool,
                    &menu,
                    show_tools,
                    show_palette,
                    &status,
                )?;
            }
            Event::KeyPress(e) => {
                let names = d.keysym(e.detail)?;
                if names.contains(&0xff1b) {
                    if !points.is_empty() {
                        points.clear();
                    } else if menu.is_open() {
                        menu.close();
                    } else {
                        break;
                    }
                }
                if e.state.contains(KeyButMask::CONTROL)
                    && (names.contains(&u32::from(b'z')) || names.contains(&u32::from(b'Z')))
                {
                    editor.undo();
                    menu = State::new(resources.menu_for_editor(false));
                }
                d.draw(
                    &editor,
                    &resources,
                    tool,
                    &menu,
                    show_tools,
                    show_palette,
                    &status,
                )?;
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
    if let Some(path) = out {
        editor.save_new_bmp(path)?;
        println!(
            "PBRUSH_SCRATCH_BMP_WRITTEN operations={}",
            editor.operations
        );
    }
    d.close()
}
