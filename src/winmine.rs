//! Independent native Minesweeper rules using historic bitmap resources.
use std::{
    error::Error,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use win31_linux::{
    model::{Action, State, BAR_H},
    resource::read_menu,
    winmine_bitmap::{set_minimum_size, upload, Bitmap, ClassicCanvas},
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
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
#[derive(Clone, Copy, Default)]
struct Cell {
    mine: bool,
    mark: u8,
    open: bool,
}
pub struct Game {
    rng: u64,
    level: Level,
    width: u16,
    height: u16,
    mines: i32,
    board: Vec<Cell>,
    visited: i32,
    seconds: i32,
    marks: bool,
    status: Status,
    exploded: Option<usize>,
}
impl Game {
    pub fn new(seed: u32, level: Level) -> Self {
        let mut g = Self {
            rng: u64::from(seed),
            level,
            width: 0,
            height: 0,
            mines: 0,
            board: vec![],
            visited: 0,
            seconds: 0,
            marks: true,
            status: Status::Playing,
            exploded: None,
        };
        g.reset(level);
        g
    }
    fn random(&mut self, n: usize) -> usize {
        self.rng = self.rng.wrapping_add(0x9e3779b97f4a7c15);
        let z = (self.rng ^ (self.rng >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
    pub fn reset(&mut self, level: Level) {
        let (_, w, h, n) = level.values();
        self.level = level;
        self.width = w as u16;
        self.height = h as u16;
        self.mines = n;
        self.board = vec![Cell::default(); (w * h) as usize];
        self.visited = 0;
        self.seconds = 0;
        self.status = Status::Playing;
        self.exploded = None;
        let mut locations: Vec<usize> = (0..self.board.len()).collect();
        for i in 0..n as usize {
            let j = i + self.random(locations.len() - i);
            locations.swap(i, j);
            self.board[locations[i]].mine = true;
        }
    }
    pub fn level(&self) -> Level {
        self.level
    }
    pub fn toggle_marks(&mut self) {
        self.marks = !self.marks;
    }
    fn index(&self, x: u16, y: u16) -> Option<usize> {
        if x == 0 || y == 0 || x > self.width || y > self.height {
            None
        } else {
            Some((y as usize - 1) * self.width as usize + x as usize - 1)
        }
    }
    fn neighbours(&self, i: usize) -> Vec<usize> {
        let w = self.width as usize;
        let x = i % w;
        let y = i / w;
        let mut v = Vec::with_capacity(8);
        for yy in y.saturating_sub(1)..=(y + 1).min(self.height as usize - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let j = yy * w + xx;
                if j != i {
                    v.push(j);
                }
            }
        }
        v
    }
    fn adjacent(&self, i: usize) -> u8 {
        self.neighbours(i)
            .iter()
            .filter(|&&n| self.board[n].mine)
            .count() as u8
    }
    pub fn snapshot(&self) -> Snapshot {
        let cells = self
            .board
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if self.exploded == Some(i) {
                    12
                } else if c.open {
                    self.adjacent(i)
                } else if self.status == Status::Lost && c.mine && c.mark != 1 {
                    10
                } else if self.status == Status::Lost && !c.mine && c.mark == 1 {
                    11
                } else if c.mark == 1 || self.status == Status::Won && c.mine {
                    14
                } else if c.mark == 2 {
                    13
                } else {
                    15
                }
            })
            .collect();
        Snapshot {
            width: self.width,
            height: self.height,
            cells,
            bombs_left: if self.status == Status::Won {
                0
            } else {
                self.mines - self.board.iter().filter(|c| c.mark == 1).count() as i32
            },
            visited: self.visited,
            target: self.board.len() as i32 - self.mines,
            seconds: self.seconds,
            button: match self.status {
                Status::Playing => 0,
                Status::Lost => 2,
                Status::Won => 3,
            },
            status: self.status,
        }
    }
    fn open(&mut self, first: usize) {
        let mut pending = vec![first];
        while let Some(i) = pending.pop() {
            if self.board[i].open || self.board[i].mark == 1 {
                continue;
            }
            if self.board[i].mine {
                self.status = Status::Lost;
                self.exploded = Some(i);
                break;
            }
            self.board[i].open = true;
            self.board[i].mark = 0;
            self.visited += 1;
            if self.adjacent(i) == 0 {
                pending.extend(self.neighbours(i));
            }
        }
    }
    pub fn reveal(&mut self, x: u16, y: u16, chord: bool) -> Snapshot {
        let Some(i) = self.index(x, y) else {
            return self.snapshot();
        };
        if self.status != Status::Playing || self.board[i].mark == 1 {
            return self.snapshot();
        }
        if chord && self.board[i].open {
            let neighbours = self.neighbours(i);
            if neighbours
                .iter()
                .filter(|&&n| self.board[n].mark == 1)
                .count()
                == self.adjacent(i) as usize
            {
                for n in neighbours {
                    self.open(n);
                    if self.status != Status::Playing {
                        break;
                    }
                }
            }
        } else if !self.board[i].open {
            if self.visited == 0 {
                if self.board[i].mine {
                    let available: Vec<_> = self
                        .board
                        .iter()
                        .enumerate()
                        .filter_map(|(j, c)| (!c.mine && j != i).then_some(j))
                        .collect();
                    let j = available[self.random(available.len())];
                    self.board[i].mine = false;
                    self.board[j].mine = true;
                }
                self.seconds = 1;
            }
            self.open(i);
        }
        if self.status == Status::Playing && self.visited == self.board.len() as i32 - self.mines {
            self.status = Status::Won;
        }
        self.snapshot()
    }
    pub fn guess(&mut self, x: u16, y: u16) -> Snapshot {
        if let Some(i) = self.index(x, y) {
            if self.status == Status::Playing && !self.board[i].open {
                self.board[i].mark = match self.board[i].mark {
                    0 => 1,
                    1 if self.marks => 2,
                    _ => 0,
                };
            }
        }
        self.snapshot()
    }
    pub fn tick(&mut self) {
        if self.status == Status::Playing && self.visited > 0 {
            self.seconds = (self.seconds + 1).min(999);
        }
    }
    fn bomb_positions(&self) -> Vec<(u16, u16)> {
        self.board
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                c.mine.then_some((
                    (i % self.width as usize + 1) as u16,
                    (i / self.width as usize + 1) as u16,
                ))
            })
            .collect()
    }
}
pub fn proof() -> Result<()> {
    let mut g = Game::new(1234, Level::Beginner);
    let b = g.bomb_positions();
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
    assert!(!g.bomb_positions().contains(&(x, y)));
    assert_eq!(g.bomb_positions().len(), 10);
    g.tick();
    assert_eq!(g.snapshot().seconds, 2);
    let after = g.bomb_positions();
    let hit = after[0];
    assert_eq!(g.reveal(hit.0, hit.1, false).status, Status::Lost);
    assert_eq!(g.snapshot().button, 2);
    g.reset(Level::Beginner);
    let mines = g.bomb_positions();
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
    assert_eq!(g.bomb_positions().len(), 40);
    g.reset(Level::Expert);
    assert_eq!(g.bomb_positions().len(), 99);
    println!("WINMINE_RUST_RULES_OK first_click_safe marks timer loss win intermediate expert");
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
    let (mut actual_w, mut actual_h) = (w, h);
    let mut canvas = ClassicCanvas::new(&c, screen.root, screen.root_depth, w, h)?;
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
    set_minimum_size(&c, win, (w / 2).max(96), (h / 2).max(110))?;
    c.map_window(win)?.check()?;
    let mut mono = false;
    let mut sprites = Sprites::new(&c, screen, root, mono)?;
    let draw = |g: &Game,
                sprites: &Sprites,
                state: &State,
                canvas: &ClassicCanvas,
                actual_w: u16,
                actual_h: u16|
     -> Result<()> {
        let drawable = canvas.drawable();
        let copy = |p: u32, x: i16, y: i16, w: u16, h: u16| -> Result<()> {
            c.copy_area(p, drawable, gc, 0, 0, x, y, w, h)?;
            Ok(())
        };
        let fill = |x: i16, y: i16, w: u16, h: u16, p: u32| -> Result<()> {
            c.change_gc(gc, &ChangeGCAux::new().foreground(p))?;
            c.poly_fill_rectangle(
                drawable,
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
            c.image_text8(drawable, gc, x, y, s.as_bytes())?;
            Ok(())
        };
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
        canvas.present(&c, win, gc, actual_w, actual_h, color)?;
        Ok(())
    };
    if smoke {
        draw(&g, &sprites, &state, &canvas, actual_w, actual_h)?;
        let a = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        g.guess(1, 1);
        draw(&g, &sprites, &state, &canvas, actual_w, actual_h)?;
        let b = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        g.reveal(3, 3, false);
        draw(&g, &sprites, &state, &canvas, actual_w, actual_h)?;
        let d = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        if a == b || b == d || g.snapshot().visited == 0 {
            return Err("native Minesweeper draw failed".into());
        }
        println!(
            "WINMINE_RUST_X11_OK original_sprites=true visited={} bomb_count={}",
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
                Event::ConfigureNotify(e) if e.window == win => {
                    actual_w = e.width;
                    actual_h = e.height;
                }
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
                    let before = dimensions(&g.snapshot());
                    let Some((click_x, click_y)) = canvas
                        .viewport(actual_w, actual_h)
                        .logical(e.event_x, e.event_y)
                    else {
                        state.close();
                        continue;
                    };
                    let old = state.is_open();
                    match state.click(click_x, click_y) {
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
                            if click_y >= BAR_H as i16 + 16
                                && click_y < BAR_H as i16 + 40
                                && click_x >= (w as i16 - 24) / 2
                                && click_x < (w as i16 + 24) / 2
                            {
                                g.reset(g.level());
                            } else if click_x >= 12 && click_y >= BAR_H as i16 + 55 {
                                let x = ((click_x - 12) / 16 + 1) as u16;
                                let y = ((click_y - BAR_H as i16 - 55) / 16 + 1) as u16;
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
                    if before != (w, h) {
                        canvas.set_size(&c, screen.root, w, h)?;
                        let minimum = ((w / 2).max(96), (h / 2).max(110));
                        set_minimum_size(&c, win, minimum.0, minimum.1)?;
                        // Only difficulty changes may request a new natural size. A
                        // reveal, flag, timer tick, or window resize never does.
                        let desired = if (actual_w, actual_h) == before {
                            (w, h)
                        } else {
                            (actual_w.max(minimum.0), actual_h.max(minimum.1))
                        };
                        if desired != (actual_w, actual_h) {
                            c.configure_window(
                                win,
                                &ConfigureWindowAux::new()
                                    .width(u32::from(desired.0))
                                    .height(u32::from(desired.1)),
                            )?;
                        }
                    }
                }
                _ => {}
            }
        }
        if Instant::now() >= next {
            let before = g.seconds;
            g.tick();
            dirty |= g.seconds != before;
            next = Instant::now() + Duration::from_secs(1);
        }
        if dirty {
            draw(&g, &sprites, &state, &canvas, actual_w, actual_h)?;
            dirty = false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
