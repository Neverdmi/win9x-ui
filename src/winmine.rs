//! Original Minesweeper core adapter with runtime original bitmap resources.
//! All game-state transitions execute the original linked RTNS.C routines.
#![allow(non_snake_case, non_upper_case_globals)]
use crate::{
    model::{Action, State, BAR_H},
    resource::read_menu,
    winmine_bitmap::{upload, Bitmap},
};
use std::{
    error::Error,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[repr(C)]
struct Pref {
    game_type: i32,
    mines: i32,
    height: i32,
    width: i32,
    x_window: i32,
    y_window: i32,
    sound: i32,
    mark: i32,
    tick: i32,
    menu: i32,
    color: i32,
    times: [i32; 3],
    begin: [i32; 32],
    inter: [i32; 32],
    expert: [i32; 32],
}
extern "C" {
    static mut Preferences: Pref;
    static mut xBoxMac: i32;
    static mut yBoxMac: i32;
    static mut dxWindow: i32;
    static mut dyWindow: i32;
    static mut rgBlk: [i8; 864];
    static mut cBombLeft: i32;
    static mut cBoxVisit: i32;
    static mut cBoxVisitMac: i32;
    static mut cBombStart: i32;
    static mut cSec: i32;
    static mut fTimer: i32;
    static mut iButtonCur: i32;
    static mut xCur: i32;
    static mut yCur: i32;
    fn StartGame();
    fn DoTimer();
    fn TrackMouse(x: i32, y: i32);
    fn MakeGuess(x: i32, y: i32);
    fn DoButton1Up();
    fn srand(seed: u32);
}
#[no_mangle]
pub static mut fBlock: i32 = 0;
#[no_mangle]
pub static mut fStatus: i32 = 0;
#[no_mangle]
pub extern "C" fn DisplayBlk(_: i32, _: i32) {}
#[no_mangle]
pub extern "C" fn DisplayGrid() {}
#[no_mangle]
pub extern "C" fn DisplayButton(_: i32) {}
#[no_mangle]
pub extern "C" fn DisplayTime() {}
#[no_mangle]
pub extern "C" fn DisplayBombCount() {}
#[no_mangle]
pub extern "C" fn PlayTune(_: i32) {} // Sound deliberately omitted.
#[no_mangle]
pub extern "C" fn KillTune() {}
#[no_mangle]
pub extern "C" fn DoEnterName() {}
#[no_mangle]
pub extern "C" fn DoDisplayBest() {}
#[no_mangle]
pub extern "C" fn AdjustWindow(_: i32) {
    unsafe {
        dxWindow = xBoxMac * 16 + 24;
        dyWindow = yBoxMac * 16 + 67;
    }
}
static SERIAL: Mutex<()> = Mutex::new(());
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Beginner,
    Intermediate,
    Expert,
}
impl Level {
    fn values(self) -> (i32, i32, i32, i32) {
        match self {
            Self::Beginner => (0, 8, 8, 10),
            Self::Intermediate => (1, 16, 16, 40),
            Self::Expert => (2, 30, 16, 99),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Playing,
    Lost,
    Won,
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<u8>,
    pub bombs_left: i32,
    pub visited: i32,
    pub target: i32,
    pub seconds: i32,
    pub button: u16,
    pub status: Status,
}
pub struct Game {
    _guard: std::sync::MutexGuard<'static, ()>,
    level: Level,
}
impl Game {
    pub fn new(seed: u32, level: Level) -> Self {
        let guard = SERIAL.lock().unwrap();
        unsafe {
            Preferences = Pref {
                game_type: 0,
                mines: 10,
                height: 8,
                width: 8,
                x_window: 0,
                y_window: 0,
                sound: 0,
                mark: 1,
                tick: 0,
                menu: 0,
                color: 1,
                times: [999; 3],
                begin: [0; 32],
                inter: [0; 32],
                expert: [0; 32],
            };
            srand(seed);
        }
        let mut game = Self {
            _guard: guard,
            level,
        };
        game.reset(level);
        game
    }
    pub fn reset(&mut self, level: Level) {
        self.level = level;
        let (t, w, h, n) = level.values();
        unsafe {
            Preferences.game_type = t;
            Preferences.width = w;
            Preferences.height = h;
            Preferences.mines = n;
            fBlock = 0;
            xCur = -1;
            yCur = -1;
            StartGame();
        }
    }
    pub fn level(&self) -> Level {
        self.level
    }
    pub fn mark_mode(&self) -> bool {
        unsafe { Preferences.mark != 0 }
    }
    pub fn toggle_marks(&mut self) {
        unsafe {
            Preferences.mark ^= 1;
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        unsafe {
            let (w, h) = (xBoxMac as u16, yBoxMac as u16);
            let mut cells = Vec::with_capacity(w as usize * h as usize);
            for y in 1..=h {
                for x in 1..=w {
                    cells.push((rgBlk[(y as usize) * 32 + x as usize] as u8) & 31);
                }
            }
            Snapshot {
                width: w,
                height: h,
                cells,
                bombs_left: cBombLeft,
                visited: cBoxVisit,
                target: cBoxVisitMac,
                seconds: cSec,
                button: iButtonCur as u16,
                status: if fStatus & 1 != 0 {
                    Status::Playing
                } else if iButtonCur == 3 {
                    Status::Won
                } else {
                    Status::Lost
                },
            }
        }
    }
    fn valid(&self, x: u16, y: u16) -> bool {
        let s = self.snapshot();
        x > 0 && y > 0 && x <= s.width && y <= s.height && s.status == Status::Playing
    }
    pub fn reveal(&mut self, x: u16, y: u16, chord: bool) -> Snapshot {
        if self.valid(x, y) {
            unsafe {
                fBlock = i32::from(chord);
                TrackMouse(x.into(), y.into());
                DoButton1Up();
                if fStatus & 1 != 0 {
                    TrackMouse(-2, -2);
                } else {
                    xCur = -2;
                    yCur = -2;
                }
                fBlock = 0;
            }
        }
        self.snapshot()
    }
    pub fn guess(&mut self, x: u16, y: u16) -> Snapshot {
        if self.valid(x, y) {
            unsafe {
                MakeGuess(x.into(), y.into());
            }
        }
        self.snapshot()
    }
    pub fn tick(&mut self) {
        unsafe {
            DoTimer();
        }
    }
    #[cfg(test)]
    fn has_bomb(&self, x: u16, y: u16) -> bool {
        unsafe { rgBlk[y as usize * 32 + x as usize] as u8 & 0x80 != 0 }
    }
}
pub fn proof() -> Result<()> {
    let mut g = Game::new(1234, Level::Beginner);
    let board = || unsafe {
        let mut bombs = vec![];
        for y in 1..=yBoxMac {
            for x in 1..=xBoxMac {
                if rgBlk[y as usize * 32 + x as usize] as u8 & 128 != 0 {
                    bombs.push((x as u16, y as u16));
                }
            }
        }
        bombs
    };
    let b = board();
    assert_eq!(b.len(), 10);
    assert_eq!(g.snapshot().visited, 0);
    assert_eq!(g.snapshot().target, 54);
    let (x, y) = b[0];
    let s = g.guess(x, y);
    assert_eq!(s.bombs_left, 9);
    assert_eq!(s.cells[(y - 1) as usize * 8 + (x - 1) as usize], 14);
    let s = g.guess(x, y);
    assert_eq!(s.bombs_left, 10);
    assert_eq!(s.cells[(y - 1) as usize * 8 + (x - 1) as usize], 13);
    assert_eq!(
        g.guess(x, y).cells[(y - 1) as usize * 8 + (x - 1) as usize],
        15
    );
    let s = g.reveal(x, y, false);
    assert_eq!(s.status, Status::Playing);
    assert!(s.visited > 0);
    assert!(!board().contains(&(x, y)));
    assert_eq!(board().len(), 10);
    g.tick();
    assert_eq!(g.snapshot().seconds, 2);
    let after = board();
    let hit = after[0];
    assert_eq!(g.reveal(hit.0, hit.1, false).status, Status::Lost);
    assert_eq!(g.snapshot().button, 2);
    g.reset(Level::Beginner);
    let mines = board();
    for y in 1..=8 {
        for x in 1..=8 {
            if !mines.contains(&(x, y)) {
                g.reveal(x, y, false);
            }
        }
    }
    let s = g.snapshot();
    assert_eq!(s.status, Status::Won);
    assert_eq!(s.visited, s.target);
    assert_eq!(s.bombs_left, 0);
    assert_eq!(s.button, 3);
    g.reset(Level::Intermediate);
    assert_eq!(board().len(), 40);
    g.reset(Level::Expert);
    assert_eq!(board().len(), 99);
    println!("WINMINE_ORIGINAL_RULES_OK first_click_safe marks timer loss win intermediate expert");
    Ok(())
}
struct Sprites {
    blocks: Vec<u32>,
    buttons: Vec<u32>,
    leds: Vec<u32>,
}
impl Sprites {
    fn new(
        c: &x11rb::rust_connection::RustConnection,
        screen: &Screen,
        root: &Path,
        mono: bool,
    ) -> Result<Self> {
        let suffix = if mono { "BW" } else { "" };
        let resource = |name: &str, w: u16, h: u16, n: u16| -> Result<Vec<u32>> {
            let src = Bitmap::load(&root.join("bmp").join(format!("{name}{suffix}.BMP")))?;
            if src.width != w || src.height != h * n {
                return Err("original sprite geometry mismatch".into());
            }
            (0..n)
                .map(|i| {
                    upload(
                        c,
                        screen.root,
                        screen.root_depth,
                        screen.default_colormap,
                        &src.bottom_tile(i, h)?,
                    )
                })
                .collect()
        };
        Ok(Self {
            blocks: resource("BLOCKS", 16, 16, 16)?,
            buttons: resource("BUTTON", 24, 24, 5)?,
            leds: resource("LED", 13, 23, 12)?,
        })
    }
}
pub fn run(root: &Path, smoke: bool) -> Result<()> {
    let menu = read_menu(root.join("messages/usa/MENU.INC"), "ID_MENU")?;
    let strings = std::fs::read_to_string(root.join("messages/usa/STRINGS.INC"))?;
    let title = strings
        .lines()
        .find(|l| l.trim_start().starts_with("ID_GAMETITLE"))
        .and_then(|l| l.split('"').nth(1))
        .ok_or("original title missing")?;
    let seed = if smoke {
        1234
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH)?.subsec_nanos()
    };
    let mut g = Game::new(seed, Level::Beginner);
    let mut state = State::new(menu);
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let font = c.generate_id()?;
    let color = c
        .alloc_color(screen.default_colormap, 0xc0c0, 0xc0c0, 0xc0c0)?
        .reply()?
        .pixel;
    let dark = c
        .alloc_color(screen.default_colormap, 0x8080, 0x8080, 0x8080)?
        .reply()?
        .pixel;
    let light = screen.white_pixel;
    let black = screen.black_pixel;
    let dimensions = |s: &Snapshot| (s.width * 16 + 24, s.height * 16 + 67 + BAR_H);
    let (w, h) = dimensions(&g.snapshot());
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        screen.root,
        0,
        0,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(color).event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(
        gc,
        win,
        &CreateGCAux::new().font(font).graphics_exposures(0u32),
    )?
    .check()?;
    let protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[delete])?;
    c.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    )?;
    c.map_window(win)?.check()?;
    let mut mono = false;
    let mut sprites = Sprites::new(&c, screen, root, mono)?;
    let copy = |p: u32, x: i16, y: i16, w: u16, h: u16| -> Result<()> {
        c.copy_area(p, win, gc, 0, 0, x, y, w, h)?;
        Ok(())
    };
    let fill = |x: i16, y: i16, w: u16, h: u16, p: u32| -> Result<()> {
        c.change_gc(gc, &ChangeGCAux::new().foreground(p))?;
        c.poly_fill_rectangle(
            win,
            gc,
            &[Rectangle {
                x,
                y,
                width: w,
                height: h,
            }],
        )?;
        Ok(())
    };
    let text = |x: i16, y: i16, s: &str| -> Result<()> {
        c.change_gc(gc, &ChangeGCAux::new().foreground(black).background(color))?;
        c.image_text8(win, gc, x, y, s.as_bytes())?;
        Ok(())
    };
    let draw = |g: &Game, sprites: &Sprites, state: &State| -> Result<()> {
        let s = g.snapshot();
        let (w, h) = dimensions(&s);
        fill(0, 0, w, h, color)?;
        let y0 = BAR_H as i16 + 55;
        fill(9, y0 - 3, s.width * 16 + 6, 3, dark)?;
        fill(9, y0 - 3, 3, s.height * 16 + 6, dark)?;
        fill(9, y0 + s.height as i16 * 16, s.width * 16 + 6, 3, light)?;
        fill(
            12 + s.width as i16 * 16,
            y0 - 3,
            3,
            s.height * 16 + 6,
            light,
        )?;
        for (y, row) in s.cells.chunks(s.width as usize).enumerate() {
            for (x, &id) in row.iter().enumerate() {
                let p = *sprites
                    .blocks
                    .get(id as usize)
                    .ok_or("invalid original cell sprite")?;
                copy(p, 12 + x as i16 * 16, y0 + y as i16 * 16, 16, 16)?;
            }
        }
        let led_y = BAR_H as i16 + 16;
        let digits = |n: i32| {
            let v = n.unsigned_abs().min(999);
            [
                if n < 0 { 11 } else { (v / 100) as usize },
                ((v / 10) % 10) as usize,
                (v % 10) as usize,
            ]
        };
        for (i, d) in digits(s.bombs_left).into_iter().enumerate() {
            copy(sprites.leds[d], 17 + 13 * i as i16, led_y, 13, 23)?;
        }
        for (i, d) in digits(s.seconds).into_iter().enumerate() {
            copy(
                sprites.leds[d],
                w as i16 - 56 + 13 * i as i16,
                led_y,
                13,
                23,
            )?;
        }
        copy(
            sprites.buttons[s.button as usize],
            (w as i16 - 24) / 2,
            led_y,
            24,
            24,
        )?;
        for r in state.bars() {
            text(r.area.x + 4, 17, &r.label)?;
        }
        for m in state.panels() {
            for r in m {
                fill(r.area.x, r.area.y, r.area.w, r.area.h, color)?;
                if r.separator {
                    fill(
                        r.area.x + 4,
                        r.area.y + 3,
                        r.area.w.saturating_sub(8),
                        1,
                        dark,
                    )?;
                } else {
                    text(r.area.x + 4, r.area.y + 17, &r.label)?;
                }
            }
        }
        c.flush()?;
        Ok(())
    };
    if smoke {
        draw(&g, &sprites, &state)?;
        let a = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        g.guess(1, 1);
        draw(&g, &sprites, &state)?;
        let b = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        g.reveal(3, 3, false);
        draw(&g, &sprites, &state)?;
        let d = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        if a == b || b == d || g.snapshot().visited == 0 {
            return Err("native Minesweeper draw failed".into());
        }
        println!(
            "WINMINE_ORIGINAL_X11_OK original_sprites=true visited={} bomb_count={}",
            g.snapshot().visited,
            g.snapshot().bombs_left
        );
        return Ok(());
    }
    let mut next = Instant::now() + Duration::from_secs(1);
    let mut dirty = true;
    loop {
        while let Some(e) = c.poll_for_event()? {
            dirty = true;
            match e {
                Event::ClientMessage(e)
                    if e.type_ == protocols && e.data.as_data32()[0] == delete =>
                {
                    return Ok(())
                }
                Event::DestroyNotify(_) => return Ok(()),
                Event::KeyPress(e) => {
                    let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    if keys.contains(&0xff1b) {
                        return Ok(());
                    }
                    if keys.contains(&0xffbf) {
                        g.reset(g.level());
                    }
                }
                Event::ButtonPress(e) => {
                    let old = state.is_open();
                    match state.click(e.event_x, e.event_y) {
                        Action::Command(cmd) => match cmd.as_str() {
                            "IDM_NEW" => g.reset(g.level()),
                            "IDM_BEGIN" => g.reset(Level::Beginner),
                            "IDM_INTER" => g.reset(Level::Intermediate),
                            "IDM_EXPERT" => g.reset(Level::Expert),
                            "IDM_MARK" => g.toggle_marks(),
                            "IDM_EXIT" => return Ok(()),
                            "IDM_COLOR" => {
                                mono = !mono;
                                let new = Sprites::new(&c, screen, root, mono)?;
                                for p in sprites
                                    .blocks
                                    .into_iter()
                                    .chain(sprites.buttons)
                                    .chain(sprites.leds)
                                {
                                    c.free_pixmap(p)?;
                                }
                                sprites = new;
                            }
                            _ => {}
                        },
                        Action::None if !old => {
                            let s = g.snapshot();
                            let (w, _) = dimensions(&s);
                            if e.event_y >= BAR_H as i16 + 16
                                && e.event_y < BAR_H as i16 + 40
                                && e.event_x >= (w as i16 - 24) / 2
                                && e.event_x < (w as i16 + 24) / 2
                            {
                                g.reset(g.level());
                            } else if e.event_x >= 12 && e.event_y >= BAR_H as i16 + 55 {
                                let x = ((e.event_x - 12) / 16 + 1) as u16;
                                let y = ((e.event_y - BAR_H as i16 - 55) / 16 + 1) as u16;
                                if e.detail == 3 {
                                    g.guess(x, y);
                                } else if e.detail == 1 || e.detail == 2 {
                                    g.reveal(
                                        x,
                                        y,
                                        e.detail == 2 || e.state.contains(KeyButMask::SHIFT),
                                    );
                                }
                                let s = g.snapshot();
                                println!(
                                    "WINMINE_STATE {:?} visited={} bombs_left={}",
                                    s.status, s.visited, s.bombs_left
                                );
                            }
                        }
                        _ => {}
                    }
                    let (w, h) = dimensions(&g.snapshot());
                    c.configure_window(
                        win,
                        &ConfigureWindowAux::new()
                            .width(u32::from(w))
                            .height(u32::from(h)),
                    )?;
                }
                _ => {}
            }
        }
        if Instant::now() >= next {
            g.tick();
            dirty = true;
            next = Instant::now() + Duration::from_secs(1);
        }
        if dirty {
            draw(&g, &sprites, &state)?;
            dirty = false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
