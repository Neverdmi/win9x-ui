use crate::{
    tutor_abi as abi,
    tutor_resource::{self as res, Bitmap, Dialog},
};
use std::{collections::BTreeMap, error::Error};
use win31_linux::{abi::Defines, model::Rect};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{
            AtomEnum, ChangeGCAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask,
            PropMode, Rectangle, WindowClass,
        },
        Event,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
struct Display {
    c: RustConnection,
    w: u32,
    g: u32,
    wp: u32,
    wd: u32,
    width: u16,
    height: u16,
    bg: u32,
    black: u32,
    white: u32,
    dark: u32,
    pal: BTreeMap<[u8; 3], u32>,
}
impl Display {
    fn open(width: u16, height: u16, bmp: &Bitmap) -> Result<Self> {
        let (c, n) = x11rb::connect(None)?;
        let s = &c.setup().roots[n];
        let alloc = |rgb: [u8; 3]| -> Result<u32> {
            Ok(c.alloc_color(
                s.default_colormap,
                u16::from(rgb[0]) * 257,
                u16::from(rgb[1]) * 257,
                u16::from(rgb[2]) * 257,
            )?
            .reply()?
            .pixel)
        };
        let bg = alloc([192; 3])?;
        let dark = alloc([80; 3])?;
        let black = s.black_pixel;
        let white = s.white_pixel;
        let mut pal = BTreeMap::new();
        for rgb in &bmp.pixels {
            if !pal.contains_key(rgb) {
                pal.insert(*rgb, alloc(*rgb)?);
            }
        }
        let w = c.generate_id()?;
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            w,
            s.root,
            0,
            0,
            width,
            height,
            0,
            WindowClass::INPUT_OUTPUT,
            s.root_visual,
            &CreateWindowAux::new().background_pixel(bg).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        let wp = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wd = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        c.change_property32(PropMode::REPLACE, w, wp, AtomEnum::ATOM, &[wd])?
            .check()?;
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Windows Tutorial",
        )?
        .check()?;
        let f = c.generate_id()?;
        c.open_font(f, b"fixed")?.check()?;
        let g = c.generate_id()?;
        c.create_gc(
            g,
            w,
            &CreateGCAux::new().font(f).foreground(black).background(bg),
        )?
        .check()?;
        c.close_font(f)?.check()?;
        c.map_window(w)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            w,
            g,
            wp,
            wd,
            width,
            height,
            bg,
            black,
            white,
            dark,
            pal,
        })
    }
    fn color(&self, p: u32) -> Result<()> {
        self.c
            .change_gc(self.g, &ChangeGCAux::new().foreground(p))?
            .check()?;
        Ok(())
    }
    fn rect(&self, r: Rect, p: u32, fill: bool) -> Result<()> {
        self.color(p)?;
        let r = Rectangle {
            x: r.x,
            y: r.y,
            width: r.w,
            height: r.h,
        };
        if fill {
            self.c.poly_fill_rectangle(self.w, self.g, &[r])?.check()?;
        } else {
            self.c.poly_rectangle(self.w, self.g, &[r])?.check()?;
        }
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str) -> Result<()> {
        let b = s
            .chars()
            .take(160)
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .collect::<Vec<_>>();
        let mut p = vec![b.len() as u8, 0];
        p.extend(b);
        self.color(self.black)?;
        self.c.poly_text8(self.w, self.g, x, y, &p)?.check()?;
        Ok(())
    }
    fn bmp(&self, r: Rect, img: &Bitmap) -> Result<()> {
        let mut by = BTreeMap::<[u8; 3], Vec<Rectangle>>::new();
        for y in 0..img.h {
            for x in 0..img.w {
                let rgb = img.pixels[y * img.w + x];
                by.entry(rgb).or_default().push(Rectangle {
                    x: r.x + x as i16,
                    y: r.y + y as i16,
                    width: 1,
                    height: 1,
                });
            }
        }
        for (rgb, rs) in by {
            self.color(self.pal[&rgb])?;
            self.c.poly_fill_rectangle(self.w, self.g, &rs)?.check()?;
        }
        Ok(())
    }
}
enum Page {
    Dialog(abi::Mode),
    Topic(String),
}
fn draw(
    x: &Display,
    page: &Page,
    menu: &Dialog,
    instr: &Dialog,
    topics: &BTreeMap<String, String>,
    bmp: &Bitmap,
    status: &str,
) -> Result<()> {
    x.rect(
        Rect {
            x: 0,
            y: 0,
            w: x.width,
            h: x.height,
        },
        x.bg,
        true,
    )?;
    match page {
        Page::Dialog(mode) => {
            let d = if *mode == abi::Mode::Menu {
                menu
            } else {
                instr
            };
            for c in &d.controls {
                let r = c.rect;
                match c.kind.as_str() {
                    "Static" => x.rect(r, x.black, true)?,
                    "TutBmpCtrl" => x.bmp(r, bmp)?,
                    "LTEXT" => {
                        for (i, s) in res::wrap(&c.label, (r.w / 6).max(4) as usize)
                            .iter()
                            .take((r.h / 12).max(1) as usize)
                            .enumerate()
                        {
                            x.text(r.x, r.y + 10 + i as i16 * 12, s)?;
                        }
                    }
                    _ => {
                        x.rect(r, x.bg, true)?;
                        x.rect(r, x.dark, false)?;
                        if c.label.is_empty() {
                            x.rect(
                                Rect {
                                    x: r.x + 4,
                                    y: r.y + 4,
                                    w: r.w - 8,
                                    h: r.h - 8,
                                },
                                x.white,
                                true,
                            )?;
                        } else {
                            x.text(r.x + 4, r.y + (r.h / 2) as i16 + 4, &c.label)?;
                        }
                    }
                }
            }
        }
        Page::Topic(key) => {
            let text = topics.get(key).ok_or("lesson topic absent")?;
            x.rect(
                Rect {
                    x: 10,
                    y: 10,
                    w: x.width - 20,
                    h: x.height - 50,
                },
                x.white,
                true,
            )?;
            for (i, s) in res::wrap(text, (x.width.saturating_sub(30) / 6) as usize)
                .iter()
                .take(((x.height - 55) / 14) as usize)
                .enumerate()
            {
                x.text(15, 25 + i as i16 * 14, s)?;
            }
            x.rect(
                Rect {
                    x: 10,
                    y: x.height as i16 - 35,
                    w: 100,
                    h: 23,
                },
                x.bg,
                true,
            )?;
            x.rect(
                Rect {
                    x: 10,
                    y: x.height as i16 - 35,
                    w: 100,
                    h: 23,
                },
                x.dark,
                false,
            )?;
            x.text(15, x.height as i16 - 20, "Contents")?;
        }
    }
    if !status.is_empty() {
        x.rect(
            Rect {
                x: 0,
                y: x.height as i16 - 18,
                w: x.width,
                h: 18,
            },
            x.bg,
            true,
        )?;
        x.text(3, x.height as i16 - 5, status)?;
    }
    x.c.flush()?;
    Ok(())
}
pub fn run(
    menu: Dialog,
    instr: Dialog,
    topics: BTreeMap<String, String>,
    bmp: Bitmap,
    defs: &Defines,
    menu_defs: &Defines,
    smoke: bool,
) -> Result<()> {
    let x = Display::open(
        menu.width.max(instr.width),
        menu.height.max(instr.height) + 20,
        &bmp,
    )?;
    let mut page = Page::Dialog(abi::Mode::Menu);
    abi::init(abi::Mode::Menu);
    let mut status = String::new();
    draw(&x, &page, &menu, &instr, &topics, &bmp, &status)?;
    if smoke {
        let h = abi::click(abi::Mode::Menu, defs.resolve("ID_START").ok_or("start ID")?);
        if h.result != menu_defs.resolve("CHG_MENU_GROUP_INTRO").map(i32::from) {
            return Err("menu routing mismatch".into());
        }
        page = Page::Topic(res::initial_topic("CHG_MENU_GROUP_INTRO").unwrap().into());
        draw(&x, &page, &menu, &instr, &topics, &bmp, &status)?;
        page = Page::Dialog(abi::Mode::Instructions);
        abi::init(abi::Mode::Instructions);
        draw(&x, &page, &menu, &instr, &topics, &bmp, &status)?;
        let h = abi::click(abi::Mode::Instructions, 2);
        if h.result != Some(1) {
            return Err("instruction exit".into());
        }
        let g = x.c.get_geometry(x.w)?.reply()?;
        println!(
            "TUTOR_X11_SMOKE_OK controls={}/{} geometry={}x{}",
            menu.controls.len(),
            instr.controls.len(),
            g.width,
            g.height
        );
    } else {
        loop {
            match x.c.wait_for_event()? {
                Event::Expose(e) if e.count == 0 => {}
                Event::ButtonPress(e) if e.detail == 1 => match &page {
                    Page::Topic(_) => {
                        if e.event_x < 115 && e.event_y >= x.height as i16 - 38 {
                            page = Page::Dialog(abi::Mode::Menu);
                            abi::init(abi::Mode::Menu);
                            status.clear();
                        }
                    }
                    Page::Dialog(mode) => {
                        let mode = *mode;
                        let d = if mode == abi::Mode::Menu {
                            &menu
                        } else {
                            &instr
                        };
                        let clicked = d.controls.iter().find(|c| {
                            c.kind.contains("PUSHBUTTON") && c.rect.contains(e.event_x, e.event_y)
                        });
                        let h = if let Some(c) = clicked {
                            abi::click(mode, c.id)
                        } else {
                            abi::blank(mode)
                        };
                        if let Some(id) = h.hints.last().or(h.cues.last()) {
                            status = format!("Original tutorial hint #{id}");
                        }
                        if let Some(result) = h.result {
                            println!("TUTOR_ORIGINAL_ROUTE mode={mode:?} result={result}");
                            if mode == abi::Mode::Instructions {
                                page = Page::Dialog(abi::Mode::Menu);
                                abi::init(abi::Mode::Menu);
                                status.clear();
                            } else if result == 0
                                || Some(result)
                                    == menu_defs.resolve("CHG_MENU_EXIT_TUTORIAL").map(i32::from)
                            {
                                break;
                            } else if Some(result)
                                == menu_defs.resolve("CHG_MENU_INSTRUCTIONS").map(i32::from)
                            {
                                page = Page::Dialog(abi::Mode::Instructions);
                                abi::init(abi::Mode::Instructions);
                                status.clear();
                            } else {
                                let route = abi::ROUTES
                                    .iter()
                                    .map(|(_, v)| *v)
                                    .find(|v| menu_defs.resolve(v).map(i32::from) == Some(result))
                                    .ok_or("unexpected original route")?;
                                let topic = res::initial_topic(route).ok_or("unsupported route")?;
                                println!("TUTOR_ORIGINAL_LESSON_TOPIC {topic}");
                                page = Page::Topic(topic.into());
                                status.clear();
                            }
                        }
                    }
                },
                Event::KeyPress(e) => {
                    let k = x.c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    if k.first() == Some(&0xff1b) {
                        match page {
                            Page::Topic(_) => {
                                page = Page::Dialog(abi::Mode::Menu);
                                abi::init(abi::Mode::Menu);
                            }
                            Page::Dialog(abi::Mode::Instructions) => {
                                abi::click(abi::Mode::Instructions, 2);
                                page = Page::Dialog(abi::Mode::Menu);
                                abi::init(abi::Mode::Menu);
                            }
                            _ => break,
                        }
                    }
                }
                Event::ClientMessage(e) if e.type_ == x.wp && e.data.as_data32()[0] == x.wd => {
                    break
                }
                Event::DestroyNotify(e) if e.window == x.w => return Ok(()),
                _ => continue,
            }
            draw(&x, &page, &menu, &instr, &topics, &bmp, &status)?;
        }
    }
    x.c.free_gc(x.g)?.check()?;
    x.c.destroy_window(x.w)?.check()?;
    x.c.flush()?;
    Ok(())
}
