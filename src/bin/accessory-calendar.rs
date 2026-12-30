//! X11 view of the locally linked original Calendar model and external resources.
#[path = "../calendar_host.rs"]
mod calendar_host;
#[path = "../classic_resize_hints.rs"]
mod size_hints;
use calendar_host::{self as cal, Calendar, Date, Locale, Rect, Snapshot};
use std::{error::Error, path::Path};
use win31_linux::{
    abi::Defines,
    model::{Action, State, BAR_H},
    resource::read_menu,
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type R<T> = Result<T, Box<dyn Error>>;
const W: i32 = 560;
const H: i32 = 400;
const GX: i32 = 16;
const GY: i32 = 84;
const MIN_W: u16 = 416;
const MIN_H: u16 = 300;
struct App {
    conn: x11rb::rust_connection::RustConnection,
    win: u32,
    gc: u32,
    black: u32,
    white: u32,
    grey: u32,
    blue: u32,
    muted: u32,
    protocol: u32,
    delete: u32,
    width: i32,
    height: i32,
}
impl App {
    fn new() -> R<Self> {
        let (conn, idx) = x11rb::connect(None)?;
        let s = &conn.setup().roots[idx];
        let win = conn.generate_id()?;
        let gc = conn.generate_id()?;
        let font = conn.generate_id()?;
        conn.open_font(font, b"fixed")?.check()?;
        let pixel = |r: u16, g: u16, b: u16| -> R<u32> {
            Ok(conn
                .alloc_color(s.default_colormap, r, g, b)?
                .reply()?
                .pixel)
        };
        let (black, white, grey, blue, muted) = (
            s.black_pixel,
            s.white_pixel,
            pixel(0xc0c0, 0xc0c0, 0xc0c0)?,
            pixel(0, 0, 0x8888)?,
            pixel(0x7777, 0x7777, 0x7777)?,
        );
        let protocol = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            win,
            s.root,
            0,
            0,
            W as u16,
            H as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(white).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Calendar",
        )?
        .check()?;
        conn.change_property32(PropMode::REPLACE, win, protocol, AtomEnum::ATOM, &[delete])?
            .check()?;
        conn.create_gc(
            gc,
            win,
            &CreateGCAux::new()
                .font(font)
                .foreground(black)
                .background(white),
        )?
        .check()?;
        size_hints::set(&conn, win, (MIN_W, MIN_H), (4096, 4096))?;
        conn.map_window(win)?.check()?;
        conn.flush()?;
        Ok(Self {
            conn,
            win,
            gc,
            black,
            white,
            grey,
            blue,
            muted,
            protocol,
            delete,
            width: W,
            height: H,
        })
    }
    fn grid_size(&self) -> (i32, i32) {
        (
            (self.width - 2 * GX).clamp(140, 4096),
            (self.height - GY - 81).clamp(120, 4096),
        )
    }
    fn note_top(&self) -> i32 {
        GY + self.grid_size().1 + 7
    }
    fn rectangle(&self, r: Rect) -> Rectangle {
        Rectangle {
            x: r.left as i16,
            y: r.top as i16,
            width: (r.right - r.left).max(0) as u16,
            height: (r.bottom - r.top).max(0) as u16,
        }
    }
    fn fill(&self, r: Rect, p: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?;
        self.conn
            .poly_fill_rectangle(self.win, self.gc, &[self.rectangle(r)])?;
        Ok(())
    }
    fn outline(&self, r: Rect, p: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?;
        self.conn
            .poly_rectangle(self.win, self.gc, &[self.rectangle(r)])?;
        Ok(())
    }
    fn text(&self, x: i32, y: i32, s: &str, fg: u32, bg: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
        let data = s
            .chars()
            .take(250)
            .map(|c| if c as u32 <= 255 { c as u8 } else { b'?' })
            .collect::<Vec<_>>();
        self.conn
            .image_text8(self.win, self.gc, x as i16, y as i16, &data)?;
        Ok(())
    }
    fn center(&self, r: Rect, s: &str, fg: u32, bg: u32) -> R<()> {
        self.text(
            r.left + (r.right - r.left - s.chars().count() as i32 * 6) / 2,
            r.top + (r.bottom - r.top + 9) / 2,
            s,
            fg,
            bg,
        )
    }
    fn menu(&self, s: &State) -> R<()> {
        self.fill(rect(0, 0, self.width, BAR_H as i32), self.grey)?;
        for row in s.bars() {
            self.text(row.area.x as i32 + 7, 18, &row.label, self.black, self.grey)?;
        }
        for p in s.panels() {
            for row in p {
                let r = menu_rect(row.area);
                self.fill(r, self.grey)?;
                if row.separator {
                    self.fill(
                        rect(r.left + 3, r.top + 3, r.right - 3, r.top + 4),
                        self.muted,
                    )?;
                } else {
                    self.text(
                        r.left + 5,
                        r.top + 17,
                        &row.label,
                        if row.enabled { self.black } else { self.muted },
                        self.grey,
                    )?;
                    if row.submenu {
                        self.text(r.right - 12, r.top + 17, ">", self.black, self.grey)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn draw(&self, c: &Calendar, s: &Snapshot, l: &Locale, m: &State, note_focus: bool) -> R<()> {
        self.fill(rect(0, 0, self.width, self.height), self.white)?;
        self.fill(rect(0, BAR_H as i32, self.width, 58), self.grey)?;
        let title = if s.day_mode {
            format!(
                "{}, {} {}, {}",
                l.weekdays[c.selected().weekday() as usize],
                l.months[c.selected().month() as usize - 1],
                c.selected().day(),
                c.selected().year()
            )
        } else {
            format!(
                "{} {}",
                l.months[c.selected().month() as usize - 1],
                c.selected().year()
            )
        };
        self.center(
            rect(36, 26, self.width - 36, 58),
            &title,
            self.black,
            self.grey,
        )?;
        for (a, b, label) in [(5, 33, "<"), (self.width - 33, self.width - 5, ">")] {
            let r = rect(a, 30, b, 54);
            self.outline(r, self.black)?;
            self.center(r, label, self.black, self.grey)?;
        }
        if !s.day_mode {
            for (i, label) in l.day_abbrevs.iter().enumerate() {
                self.center(
                    rect(GX + s.columns[i], 58, GX + s.columns[i + 1], GY),
                    label,
                    self.black,
                    self.white,
                )?;
            }
            // The original grid and selection rectangles are the only layout inputs.
            for week in 0..s.weeks as usize {
                for day in 0..7 {
                    self.outline(
                        rect(
                            GX + s.columns[day],
                            GY + s.rows[week],
                            GX + s.columns[day + 1],
                            GY + s.rows[week + 1],
                        ),
                        self.black,
                    )?;
                }
            }
            for d in &s.days {
                let r = rect(
                    GX + d.area.left,
                    GY + d.area.top,
                    GX + d.area.right,
                    GY + d.area.bottom,
                );
                let selected = d.day == c.selected().day();
                let (bg, fg) = if selected {
                    (self.blue, self.white)
                } else {
                    (self.white, self.black)
                };
                self.fill(r, bg)?;
                self.center(r, &cal::day_text(d.day), fg, bg)?;
                if d.flags & cal::TODAY_BIT != 0 {
                    self.outline(rect(r.left + 3, r.top + 3, r.right - 3, r.bottom - 3), fg)?;
                }
                if d.flags & cal::MARK_MASK != 0 {
                    self.outline(rect(r.left + 12, r.top + 8, r.right - 12, r.bottom - 8), fg)?;
                }
            }
            self.outline(
                rect(16, self.note_top(), self.width - 16, self.height - 7),
                if note_focus { self.blue } else { self.black },
            )?;
            let p = format!("{}: {}", c.selected().iso(), c.note().replace('\n', " "));
            let p: String = p
                .chars()
                .take(((self.width - 40) / 6).max(1) as usize)
                .collect();
            self.text(20, self.note_top() + 18, &p, self.black, self.white)?;
        } else {
            // Day mode opened by the original MouseSelectDay callback. The
            // editable native note host is deliberately not a .CAL file writer.
            self.outline(
                rect(16, 65, self.width - 16, self.height - 8),
                if note_focus { self.blue } else { self.black },
            )?;
            let columns = ((self.width - 44) / 6).max(1) as usize;
            let rows = ((self.height - 92) / 13 + 1).max(1) as usize;
            let mut lines = Vec::<String>::new();
            for line in c.note().split('\n') {
                let chars: Vec<char> = line.chars().collect();
                if chars.is_empty() {
                    lines.push(String::new());
                } else {
                    for chunk in chars.chunks(columns) {
                        lines.push(chunk.iter().collect());
                    }
                }
            }
            let start = if note_focus {
                lines.len().saturating_sub(rows)
            } else {
                0
            };
            for (i, line) in lines.iter().skip(start).take(rows).enumerate() {
                self.text(22, 83 + i as i32 * 13, line, self.black, self.white)?;
            }
        }
        self.menu(m)?;
        self.conn.flush()?;
        Ok(())
    }
}
fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}
fn menu_rect(r: win31_linux::model::Rect) -> Rect {
    rect(
        r.x as i32,
        r.y as i32,
        r.x as i32 + r.w as i32,
        r.y as i32 + r.h as i32,
    )
}
fn shift_day(c: &mut Calendar, delta: i32, size: (i32, i32)) -> Snapshot {
    let n = (c.selected().day_number() as i32 + delta).clamp(0, 0xab35);
    c.select(Date::from_number(n as u16).unwrap(), size.0, size.1)
}
fn nav(c: &mut Calendar, s: &Snapshot, next: bool, size: (i32, i32)) -> Snapshot {
    if s.day_mode {
        shift_day(c, if next { 1 } else { -1 }, size)
    } else {
        c.next_month(next, size.0, size.1)
    }
}
fn read_locale(path: &Path) -> R<Locale> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut b)?;
    let text = b.into_iter().map(char::from).collect::<String>();
    Ok(Locale::parse(&text)?)
}
fn main() -> R<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a == ["--proof"] {
        cal::proof();
        println!("ORIGINAL_CALENDAR_PROOF_OK date range, leap/sticky month, marks, grid and mouse");
        return Ok(());
    }
    if a.len() < 2 {
        return Err(
            "usage: accessory-calendar CALENDAR.RC CAL.H [--date YYYY-MM-DD] [--smoke]".into(),
        );
    }
    let locale = read_locale(Path::new(&a[0]))?;
    let mut menu = State::new(read_menu(&a[0], "1")?);
    let ids = Defines::read(&a[1])?;
    let today = Date::today_utc();
    let mut date = today;
    let mut smoke = false;
    let mut flags = a[2..].iter();
    while let Some(f) = flags.next() {
        match f.as_str() {
            "--date" => {
                date = Date::parse(flags.next().ok_or("missing date")?).ok_or("unsupported date")?
            }
            "--smoke" => smoke = true,
            _ => return Err("unknown option".into()),
        }
    }
    let mut app = App::new()?;
    let (mut gw, mut gh) = app.grid_size();
    let mut c = Calendar::new(date, today);
    let mut s = c.snapshot(gw, gh);
    let mut note_focus = false;
    app.draw(&c, &s, &locale, &menu, note_focus)?;
    if smoke {
        let d = s.days[0].area;
        s = c.click(
            (d.left + d.right) / 2,
            (d.top + d.bottom) / 2,
            false,
            gw,
            gh,
        );
        assert_eq!(s.selected.day(), 1);
        s = c.mark(gw, gh);
        assert!(s.days[0].flags & cal::MARK_BOX != 0);
        app.draw(&c, &s, &locale, &menu, false)?;
        let g = app.conn.get_geometry(app.win)?.reply()?;
        println!(
            "ORIGINAL_CALENDAR_X11_OK geometry={}x{} days={} selected={} mark=1",
            g.width,
            g.height,
            s.days.len(),
            c.selected().iso()
        );
        app.conn.destroy_window(app.win)?.check()?;
        return Ok(());
    }
    let mut last_click: Option<(Date, u32)> = None;
    loop {
        match app.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => app.draw(&c, &s, &locale, &menu, note_focus)?,
            Event::ConfigureNotify(e) if e.window == app.win => {
                app.width = i32::from(e.width).clamp(1, 4096);
                app.height = i32::from(e.height).clamp(1, 4096);
                (gw, gh) = app.grid_size();
                s = c.snapshot(gw, gh);
                last_click = None;
                app.draw(&c, &s, &locale, &menu, note_focus)?;
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                let (x, y) = (e.event_x as i32, e.event_y as i32);
                if menu.is_open() || y < BAR_H as i32 {
                    if let Action::Command(sym) = menu.click(e.event_x, e.event_y) {
                        if let Some(id) = ids.resolve(&sym) {
                            if Some(id) == ids.resolve("IDCM_EXIT") {
                                break;
                            } else if Some(id) == ids.resolve("IDCM_PREVIOUS") {
                                s = nav(&mut c, &s, false, (gw, gh));
                            } else if Some(id) == ids.resolve("IDCM_NEXT") {
                                s = nav(&mut c, &s, true, (gw, gh));
                            } else if Some(id) == ids.resolve("IDCM_TODAY") {
                                s = c.select(today, gw, gh);
                            } else if Some(id) == ids.resolve("IDCM_DAY") {
                                c.set_day_mode(true);
                                s = c.snapshot(gw, gh);
                                note_focus = true;
                            } else if Some(id) == ids.resolve("IDCM_MONTH") {
                                c.set_day_mode(false);
                                s = c.snapshot(gw, gh);
                                note_focus = false;
                            } else if Some(id) == ids.resolve("IDCM_MARK") {
                                s = c.mark(gw, gh);
                            } else {
                                println!("Unsupported original Calendar command {sym}={id}");
                            }
                        }
                    }
                } else if y < 58 && x < 36 {
                    s = nav(&mut c, &s, false, (gw, gh));
                } else if y < 58 && x > app.width - 36 {
                    s = nav(&mut c, &s, true, (gw, gh));
                } else if !s.day_mode
                    && (GY..=GY + gh).contains(&y)
                    && (GX - 1..=GX + gw).contains(&x)
                {
                    let before = c.selected();
                    s = c.click(x - GX, y - GY, false, gw, gh);
                    if s.selected != before
                        || s.days.iter().any(|d| {
                            d.day == s.selected.day()
                                && x - GX >= d.area.left
                                && x - GX <= d.area.right
                                && y - GY >= d.area.top
                                && y - GY <= d.area.bottom
                        })
                    {
                        let dbl = last_click
                            .is_some_and(|(d, t)| d == s.selected && e.time.wrapping_sub(t) <= 400);
                        if dbl {
                            s = c.click(x - GX, y - GY, true, gw, gh);
                            last_click = None;
                            note_focus = true;
                        } else {
                            last_click = Some((s.selected, e.time));
                            note_focus = false;
                        }
                        println!(
                            "ORIGINAL_CALENDAR_SELECTED {} day_mode={}",
                            s.selected.iso(),
                            s.day_mode
                        );
                    }
                } else if s.day_mode || y >= app.note_top() {
                    note_focus = true;
                    last_click = None;
                }
                app.draw(&c, &s, &locale, &menu, note_focus)?;
            }
            Event::KeyPress(e) => {
                let map = app.conn.get_keyboard_mapping(e.detail, 1)?.reply()?;
                let shift = u16::from(e.state) & 1 != 0;
                let keysym = map
                    .keysyms
                    .get(usize::from(shift))
                    .copied()
                    .filter(|v| *v != 0)
                    .unwrap_or_else(|| map.keysyms.first().copied().unwrap_or(0));
                match keysym {
                    0xff1b => {
                        if menu.is_open() {
                            menu.close();
                        } else if note_focus {
                            note_focus = false;
                        } else {
                            break;
                        }
                    }
                    0xffc5 => {
                        c.set_day_mode(true);
                        s = c.snapshot(gw, gh);
                        note_focus = true;
                    }
                    0xffc6 => {
                        c.set_day_mode(false);
                        s = c.snapshot(gw, gh);
                        note_focus = false;
                    }
                    0xffc3 => {
                        s = c.mark(gw, gh);
                        println!(
                            "ORIGINAL_CALENDAR_MARK {} flags={}",
                            c.selected().iso(),
                            s.days[c.selected().day() as usize - 1].flags
                        );
                    }
                    0xff55 => s = nav(&mut c, &s, false, (gw, gh)),
                    0xff56 => s = nav(&mut c, &s, true, (gw, gh)),
                    0xff51 if !note_focus => s = shift_day(&mut c, -1, (gw, gh)),
                    0xff53 if !note_focus => s = shift_day(&mut c, 1, (gw, gh)),
                    0xff52 if !note_focus => s = shift_day(&mut c, -7, (gw, gh)),
                    0xff54 if !note_focus => s = shift_day(&mut c, 7, (gw, gh)),
                    0xff08 if note_focus => c.edit_note('\u{8}'),
                    0xff0d if note_focus => c.edit_note('\n'),
                    k if note_focus && (0x20..=0x7e).contains(&k) => {
                        c.edit_note(char::from_u32(k).unwrap())
                    }
                    _ => {}
                }
                app.draw(&c, &s, &locale, &menu, note_focus)?;
            }
            Event::ClientMessage(e)
                if e.type_ == app.protocol && e.data.as_data32()[0] == app.delete =>
            {
                break
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::Error(e) => return Err(format!("X11 error {e:?}").into()),
            _ => {}
        }
    }
    app.conn.destroy_window(app.win)?.check()?;
    Ok(())
}
