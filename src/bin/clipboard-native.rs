#[path = "../clipboard_abi.rs"]
mod host;
#[path = "../resize_menu_min.rs"]
mod resize_menu_min;
use std::{collections::BTreeMap, error::Error, fs};
use win31_linux::{
    abi::Defines,
    model::{Action, Rect, State},
    resource::{read_menu, Entry, Menu},
};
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
};
type Res<T> = Result<T, Box<dyn Error>>;
fn strings(rc: &str, header: &Defines) -> BTreeMap<u16, String> {
    let formats = [
        ("CF_TEXT", 1),
        ("CF_BITMAP", 2),
        ("CF_METAFILEPICT", 3),
        ("CF_SYLK", 4),
        ("CF_DIF", 5),
        ("CF_TIFF", 6),
        ("CF_OEMTEXT", 7),
        ("CF_DIB", 8),
        ("CF_PALETTE", 9),
        ("CF_PENDATA", 10),
        ("CF_RIFF", 11),
        ("CF_WAVE", 12),
        ("CF_OWNERDISPLAY", 0x80),
        ("CF_DSPTEXT", 0x81),
        ("CF_DSPBITMAP", 0x82),
        ("CF_DSPMETAFILEPICT", 0x83),
    ];
    let mut out = BTreeMap::new();
    for line in rc.lines() {
        let line = line.trim();
        let key = line
            .split(|ch: char| ch == ',' || ch.is_whitespace())
            .next()
            .unwrap_or("");
        if !key.starts_with("IDS_") && !key.starts_with("CF_") {
            continue;
        }
        let id = header
            .resolve(key)
            .or_else(|| formats.iter().find(|(n, _)| *n == key).map(|(_, id)| *id));
        if let Some(id) = id {
            if let Some((_, text)) = line.split_once('"') {
                if let Some((value, _)) = text.rsplit_once('"') {
                    out.insert(id, value.into());
                }
            }
        }
    }
    out
}
fn model(base: &Menu) -> State {
    let mut menu = base.clone();
    let s = host::snapshot();
    for (index, e) in menu.entries.iter_mut().enumerate() {
        let Entry::Popup { entries, .. } = e else {
            continue;
        };
        for item in entries.iter_mut() {
            if let Entry::Item {
                command,
                enabled,
                label,
                ..
            } = item
            {
                *enabled = match command.as_str() {
                    "CBM_EXIT" => true,
                    "CBM_CLEAR" => s.enabled.get(&host::CLEAR) == Some(&true),
                    "CBM_AUTO" => s.format_count > 0,
                    _ => false,
                };
                if command == "CBM_AUTO" && s.checked == host::AUTO {
                    *label = format!("[x] {label}");
                }
            }
        }
        if index == 2 && s.format_count > 0 {
            for fmt in &s.items {
                entries.push(Entry::Item {
                    label: if s.checked == fmt.id {
                        format!("[x] {}", fmt.name)
                    } else {
                        fmt.name.clone()
                    },
                    command: fmt.id.to_string(),
                    enabled: fmt.flags & 1 == 0,
                    flags: vec![],
                });
            }
        }
    }
    State::new(menu)
}
fn proof(strings: BTreeMap<u16, String>) -> Res<()> {
    host::start(strings.clone());
    let s = host::snapshot();
    assert_eq!(s.items.len(), 3);
    assert_eq!(host::best(host::AUTO), host::TEXT);
    assert!(s
        .items
        .iter()
        .any(|v| v.id == host::CUSTOM && v.flags & 1 == 1));
    assert!(host::choose(host::OEM));
    assert_eq!(host::best(host::OEM), host::OEM);
    assert!(host::lines(300)[0].contains("OEM"));
    assert!(!host::choose(host::CUSTOM));
    host::remove_fixture(host::OEM);
    assert_eq!(host::snapshot().selected, host::AUTO);
    assert_eq!(host::lines(300)[1], "One     Two");
    assert!(!host::clear(false, false));
    assert_eq!(host::snapshot().format_count, 2);
    assert!(host::clear(true, true));
    assert_eq!(host::snapshot().format_count, 2);
    assert!(host::snapshot().prompts.len() >= 3);
    assert!(host::clear(true, false));
    assert_eq!(host::snapshot().format_count, 0);
    assert_eq!(host::snapshot().enabled.get(&host::CLEAR), Some(&false));
    assert!(host::lines(300).is_empty());
    let final_state = host::snapshot();
    assert!(final_state.invalidations > 0);
    println!("CLIPBOARD_ORIGINAL_HANDLER_PASS {:?}", final_state);
    Ok(())
}
struct Paint<'a> {
    c: &'a RustConnection,
    w: u32,
    width: u16,
    height: u16,
    gc: u32,
    gray: u32,
    black: u32,
    white: u32,
}
impl Paint<'_> {
    fn fill(&self, area: Rect, color: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: area.x,
                    y: area.y,
                    width: area.w,
                    height: area.h,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn frame(&self, area: Rect) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?
            .check()?;
        self.c
            .poly_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: area.x,
                    y: area.y,
                    width: area.w.saturating_sub(1),
                    height: area.h.saturating_sub(1),
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, fg: u32, bg: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?
            .check()?;
        let bytes: Vec<_> = s
            .chars()
            .map(|ch| if ch.is_ascii() { ch as u8 } else { b'?' })
            .take(usize::from(self.width.saturating_sub(x.max(0) as u16) / 6).min(120))
            .collect();
        self.c.image_text8(self.w, self.gc, x, y, &bytes)?.check()?;
        Ok(())
    }
}
fn confirm_layout(width: u16, height: u16) -> (Rect, Rect, Rect) {
    let panel_width = width.saturating_sub(10).min(390);
    let x = (width.saturating_sub(panel_width) / 2) as i16;
    let y = (height.saturating_sub(118) / 2 + 19) as i16;
    let panel = Rect {
        x,
        y,
        w: panel_width,
        h: 118,
    };
    let middle = x + panel_width as i16 / 2;
    let yes = Rect {
        x: middle - 120,
        y: y + 77,
        w: 90,
        h: 30,
    };
    let no = Rect {
        x: middle - 10,
        y: y + 77,
        w: 90,
        h: 30,
    };
    (panel, yes, no)
}
fn visible_lines(height: u16) -> usize {
    usize::from(height.saturating_sub(75) / 17).max(1)
}
fn draw(p: &Paint<'_>, state: &State, prompt: bool, offset: usize) -> Res<()> {
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: p.width,
            h: p.height,
        },
        p.white,
    )?;
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: p.width,
            h: 26,
        },
        p.gray,
    )?;
    let lines = host::lines(p.width.saturating_sub(20));
    for (i, line) in lines
        .iter()
        .skip(offset)
        .take(visible_lines(p.height))
        .enumerate()
    {
        p.text(8, 45 + i as i16 * 17, line, p.black, p.white)?;
    }
    p.fill(
        Rect {
            x: 0,
            y: p.height.saturating_sub(30) as i16,
            w: p.width,
            h: 30,
        },
        p.gray,
    )?;
    let status = if lines.len() > visible_lines(p.height) {
        format!("Scratch clipboard (scroll {}/{})", offset + 1, lines.len())
    } else {
        "Private scratch clipboard; no system clipboard access.".into()
    };
    p.text(
        8,
        p.height.saturating_sub(11) as i16,
        &status,
        p.black,
        p.gray,
    )?;
    for row in state.bars().iter().chain(state.panels().iter().flatten()) {
        p.fill(row.area, p.gray)?;
        p.frame(row.area)?;
        if !row.separator {
            p.text(
                row.area.x + 7,
                row.area.y + 17,
                &row.label,
                if row.enabled { p.black } else { p.white },
                p.gray,
            )?;
        }
    }
    if prompt {
        let s = host::snapshot();
        if let Some((title, msg)) = s.prompts.last() {
            let (panel, yes, no) = confirm_layout(p.width, p.height);
            p.fill(panel, p.gray)?;
            p.frame(panel)?;
            p.text(panel.x + 10, panel.y + 20, title, p.black, p.gray)?;
            p.text(panel.x + 10, panel.y + 46, msg, p.black, p.gray)?;
            for (r, label) in [(yes, "Yes"), (no, "No")] {
                p.frame(r)?;
                p.text(r.x + 25, r.y + 20, label, p.black, p.gray)?;
            }
        }
    }
    p.c.flush()?;
    Ok(())
}
fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() < 2
        || args.len() > 3
        || args.len() == 3 && args[2] != "--proof" && args[2] != "--smoke"
    {
        return Err("usage: clipboard-native CLIPBRD.H CLIPBRD.RC [--proof|--smoke]".into());
    }
    let ids = Defines::read(&args[0])?;
    let rc = fs::read_to_string(&args[1])?;
    let strings = strings(&rc, &ids);
    if args.get(2).is_some_and(|s| s == "--proof") {
        return proof(strings);
    }
    let title = strings.get(&100).cloned().ok_or("missing title")?;
    host::start(strings);
    let base = read_menu(&args[1], "CBMENU")?;
    let mut state = model(&base);
    let min = resize_menu_min::minimum_with_menus(&state, (400, 180));
    let width = 520u16.max(min.0);
    let height = 290u16.max(min.1);
    let (c, n) = x11rb::connect(None)?;
    let s = &c.setup().roots[n];
    let w = c.generate_id()?;
    let gc = c.generate_id()?;
    let gray = c
        .alloc_color(s.default_colormap, 0xc000, 0xc000, 0xc000)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        w,
        s.root,
        0,
        0,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(s.white_pixel)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
    )?
    .check()?;
    let proto = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, w, proto, AtomEnum::ATOM, &[delete])?
        .check()?;
    c.change_property8(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    )?
    .check()?;
    let font = c.generate_id()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(gc, w, &CreateGCAux::new().font(font))?
        .check()?;
    let mut normal = [0u32; 18];
    normal[0] = 1 << 4;
    normal[5] = u32::from(min.0);
    normal[6] = u32::from(min.1);
    c.change_property32(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NORMAL_HINTS,
        AtomEnum::WM_SIZE_HINTS,
        &normal,
    )?
    .check()?;
    c.map_window(w)?.check()?;
    let mut p = Paint {
        c: &c,
        w,
        width,
        height,
        gc,
        gray,
        black: s.black_pixel,
        white: s.white_pixel,
    };
    let mut prompt = false;
    let mut offset = 0usize;
    draw(&p, &state, false, offset)?;
    if args.len() == 3 {
        assert_eq!(host::snapshot().items.len(), 3);
        host::choose(host::OEM);
        state = model(&base);
        draw(&p, &state, false, offset)?;
        assert!(host::lines(500)[0].contains("OEM"));
        host::clear(false, false);
        draw(&p, &state, true, offset)?;
        host::clear(true, false);
        state = model(&base);
        draw(&p, &state, false, offset)?;
        assert_eq!(host::snapshot().format_count, 0);
        assert_eq!(c.get_geometry(w)?.reply()?.width, width);
        println!("CLIPBOARD_ORIGINAL_X11_PASS dynamic menu and text, clear scratch only");
        return Ok(());
    }
    loop {
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ConfigureNotify(e) if e.window == w => {
                p.width = e.width;
                p.height = e.height;
            }
            Event::ButtonPress(e) if matches!(e.detail, 4 | 5) && !prompt && !state.is_open() => {
                offset = if e.detail == 4 {
                    offset.saturating_sub(1)
                } else {
                    offset + 1
                };
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if prompt {
                    let (_, yes, no) = confirm_layout(p.width, p.height);
                    if yes.contains(e.event_x, e.event_y) {
                        host::clear(true, false);
                        prompt = false;
                        state = model(&base);
                    } else if no.contains(e.event_x, e.event_y) {
                        prompt = false;
                    }
                } else if let Action::Command(id) = state.click(e.event_x, e.event_y) {
                    match id.as_str() {
                        "CBM_EXIT" => break,
                        "CBM_CLEAR" => {
                            host::clear(false, false);
                            prompt = true;
                        }
                        "CBM_AUTO" => {
                            host::choose(host::AUTO);
                            offset = 0;
                            state = model(&base);
                        }
                        other => {
                            if let Ok(id) = other.parse() {
                                host::choose(id);
                                offset = 0;
                                state = model(&base);
                            }
                        }
                    }
                }
            }
            Event::KeyPress(e) => {
                let syms = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                if syms.contains(&0xff1b) {
                    if prompt {
                        prompt = false;
                    } else if state.is_open() {
                        state.close();
                    } else {
                        break;
                    }
                }
                if syms.contains(&0xffff) && !prompt && host::snapshot().format_count > 0 {
                    host::clear(false, false);
                    prompt = true;
                }
            }
            Event::ClientMessage(e) if e.type_ == proto && e.data.as_data32()[0] == delete => break,
            Event::DestroyNotify(e) if e.window == w => return Ok(()),
            _ => {}
        }
        offset = offset.min(
            host::lines(p.width.saturating_sub(20))
                .len()
                .saturating_sub(visible_lines(p.height)),
        );
        draw(&p, &state, prompt, offset)?;
    }
    Ok(())
}
