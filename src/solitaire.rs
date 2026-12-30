//! Native host for original Klondike game rules, deck/deal/move state and card assets.
use std::{
    collections::BTreeMap,
    error::Error,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use win31_linux::{
    model::{Action, State, BAR_H},
    resource::read_menu,
    winmine_bitmap::{upload, Bitmap},
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
extern "C" {
    fn sol_start(seed: u32, deal: i32) -> i32;
    fn sol_count(col: i32) -> i32;
    fn sol_card(col: i32, i: i32) -> i32;
    fn sol_stock() -> i32;
    fn sol_flip(col: i32) -> i32;
    fn sol_move(src: i32, i: i32, dst: i32) -> i32;
    fn sol_won() -> i32;
    fn sol_repeats() -> i32;
    fn sol_fixture_winnable();
    fn sol_fixture_tableau();
}
static SERIAL: Mutex<()> = Mutex::new(());
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: u8,
    pub up: bool,
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub columns: Vec<Vec<Card>>,
    pub won: bool,
    pub repeats: i32,
}
impl Snapshot {
    pub fn invariant(&self) -> bool {
        let mut counts = [0u8; 52];
        let mut n = 0;
        for col in &self.columns {
            for c in col {
                if c.id >= 52 {
                    return false;
                }
                counts[c.id as usize] = counts[c.id as usize].saturating_add(1);
                n += 1;
            }
        }
        n == 52 && counts.iter().all(|n| *n == 1)
    }
}
pub struct Game {
    _guard: std::sync::MutexGuard<'static, ()>,
    deal: i32,
}
impl Game {
    pub fn new(seed: u32, deal: i32) -> Result<Self> {
        let guard = SERIAL.lock().unwrap();
        let mut g = Self {
            _guard: guard,
            deal,
        };
        g.reset(seed)?;
        Ok(g)
    }
    pub fn reset(&mut self, seed: u32) -> Result<()> {
        if unsafe { sol_start(seed, self.deal) } == 0 {
            return Err("original KlondDeal failed".into());
        }
        if !self.snapshot().invariant() {
            return Err("original card invariant".into());
        }
        Ok(())
    }
    pub fn snapshot(&self) -> Snapshot {
        let columns = (0..13)
            .map(|n| {
                let count = unsafe { sol_count(n) };
                assert!((0..=52).contains(&count));
                (0..count)
                    .map(|i| {
                        let c = unsafe { sol_card(n, i) };
                        assert!(c >= 0);
                        Card {
                            id: (c & 255) as u8,
                            up: c & 256 != 0,
                        }
                    })
                    .collect()
            })
            .collect();
        Snapshot {
            columns,
            won: unsafe { sol_won() != 0 },
            repeats: unsafe { sol_repeats() },
        }
    }
    pub fn stock(&mut self) -> bool {
        unsafe { sol_stock() != 0 }
    }
    pub fn flip(&mut self, col: usize) -> bool {
        col < 13 && unsafe { sol_flip(col as i32) != 0 }
    }
    pub fn move_cards(&mut self, src: usize, i: usize, dst: usize) -> bool {
        src < 13 && dst < 13 && i < 52 && unsafe { sol_move(src as i32, i as i32, dst as i32) != 0 }
    }
    pub fn deal_count(&self) -> i32 {
        self.deal
    }
}
pub fn proof() -> Result<()> {
    let mut g = Game::new(1234, 3)?;
    let s = g.snapshot();
    assert!(s.invariant());
    assert_eq!(s.columns[0].len(), 24);
    assert_eq!(s.columns[1].len(), 0);
    for (i, c) in s.columns[6..].iter().enumerate() {
        assert_eq!(c.len(), i + 1);
        assert!(c.last().unwrap().up);
        assert!(c[..i].iter().all(|c| !c.up));
    }
    assert!(g.stock());
    let s = g.snapshot();
    assert!(s.invariant());
    assert_eq!(s.columns[0].len(), 21);
    assert_eq!(s.columns[1].len(), 3);
    assert!(s.columns[1].iter().all(|x| x.up));
    for _ in 0..7 {
        assert!(g.stock());
    }
    assert_eq!(g.snapshot().columns[0].len(), 0);
    assert!(g.stock());
    let s = g.snapshot();
    assert!(s.invariant());
    assert_eq!(s.columns[0].len(), 24);
    assert_eq!(s.columns[1].len(), 0);
    assert_eq!(s.repeats, 1);
    unsafe {
        sol_fixture_tableau();
    }
    assert!(g.snapshot().invariant());
    assert!(!g.move_cards(10, 0, 7));
    assert!(g.move_cards(10, 0, 6));
    assert!(g.snapshot().invariant());
    assert_eq!(g.snapshot().columns[6].len(), 2);
    unsafe {
        sol_fixture_winnable();
    }
    assert!(!g.snapshot().won);
    assert!(!g.move_cards(6, 0, 3));
    for i in 0..4 {
        assert!(g.move_cards(6 + i, 0, 2 + i));
    }
    let final_state = g.snapshot();
    assert!(final_state.won && final_state.invariant());
    assert!(final_state.columns[2..6].iter().all(|c| c.len() == 13));
    drop(g);
    let mut g = Game::new(1234, 1)?;
    assert!(g.stock());
    assert_eq!(g.snapshot().columns[1].len(), 1);
    println!("SOLITAIRE_ORIGINAL_RULES_OK deal52 stock3 recycle tableau_invalid_valid foundation_invalid_valid won52 stock1");
    Ok(())
}
pub struct Assets {
    faces: Vec<Bitmap>,
    backs: Vec<Bitmap>,
    ghost: Bitmap,
    recycle: Bitmap,
    empty: Bitmap,
}
impl Assets {
    pub fn load(root: &Path) -> Result<Self> {
        let defs = std::fs::read_to_string(root.join("SOL.H"))?;
        let rc = std::fs::read_to_string(root.join("messages/usa/CARDS.RC"))?;
        if defs.len() > 1024 * 1024 || rc.len() > 1024 * 1024 {
            return Err("resource limit".into());
        }
        let mut ids = BTreeMap::new();
        for l in defs.lines() {
            let mut s = l.split_whitespace();
            if s.next() == Some("#define") {
                if let (Some(k), Some(v)) = (s.next(), s.next()) {
                    if let Ok(n) = v.parse::<u16>() {
                        ids.insert(k.to_string(), n);
                    }
                }
            }
        }
        let mut paths = BTreeMap::new();
        for l in rc.lines() {
            let s: Vec<_> = l.split_whitespace().collect();
            if s.len() >= 3 && s[1] == "BITMAP" {
                if let Some(&id) = ids.get(s[0]) {
                    let p = s
                        .last()
                        .unwrap()
                        .rsplit('\\')
                        .next()
                        .unwrap()
                        .to_ascii_uppercase();
                    if p.contains('/')
                        || p.contains(':')
                        || !p.ends_with(".DIB")
                        || p.contains("..")
                    {
                        return Err("invalid card resource path".into());
                    }
                    paths.insert(id, p);
                }
            }
        }
        let read = |id: u16| -> Result<Bitmap> {
            let p = paths.get(&id).ok_or("original card resource missing")?;
            let img = Bitmap::load(&root.join("bmp").join(p))?;
            if img.width != 71 || img.height != 96 {
                return Err(format!("unexpected card geometry: {p}").into());
            }
            Ok(img)
        };
        let faces = (0..52)
            .map(|cd| read((cd % 4) * 13 + cd / 4 + 1))
            .collect::<Result<Vec<_>>>()?;
        let backs = (1..=12)
            .map(|n| {
                let id = *ids
                    .get(&format!("IDFACEDOWN{n}"))
                    .ok_or("missing card back")?;
                read(id)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            faces,
            backs,
            ghost: read(*ids.get("IDGHOST").ok_or("ghost")?)?,
            recycle: read(*ids.get("IDO").ok_or("stock O")?)?,
            empty: read(*ids.get("IDX").ok_or("stock X")?)?,
        })
    }
}
struct Pixmaps {
    faces: Vec<u32>,
    backs: Vec<u32>,
    ghost: u32,
    recycle: u32,
    empty: u32,
}
impl Pixmaps {
    fn new(
        c: &x11rb::rust_connection::RustConnection,
        s: &Screen,
        assets: &Assets,
    ) -> Result<Self> {
        let load = |b: &Bitmap| upload(c, s.root, s.root_depth, s.default_colormap, b);
        Ok(Self {
            faces: assets.faces.iter().map(load).collect::<Result<Vec<_>>>()?,
            backs: assets.backs.iter().map(load).collect::<Result<Vec<_>>>()?,
            ghost: load(&assets.ghost)?,
            recycle: load(&assets.recycle)?,
            empty: load(&assets.empty)?,
        })
    }
}
const CW: i16 = 71;
const CH: i16 = 96;
const STEP: i16 = 81;
const TOP: i16 = 10 + BAR_H as i16;
const TABLE: i16 = 125 + BAR_H as i16;
const WIDTH: u16 = 580;
const HEIGHT: u16 = 520;
fn origin(col: usize) -> (i16, i16) {
    match col {
        0 => (10, TOP),
        1 => (10 + STEP, TOP),
        2..=5 => (10 + (col as i16 + 1) * STEP, TOP),
        6..=12 => (10 + (col as i16 - 6) * STEP, TABLE),
        _ => (0, 0),
    }
}
fn cards(s: &Snapshot, col: usize) -> Vec<(usize, i16, i16)> {
    let (vx, vy) = origin(col);
    let list = &s.columns[col];
    if col == 0 || col >= 2 && col <= 5 {
        return list
            .len()
            .checked_sub(1)
            .map(|i| vec![(i, vx, vy)])
            .unwrap_or_default();
    }
    if col == 1 {
        return list
            .iter()
            .enumerate()
            .skip(list.len().saturating_sub(3))
            .enumerate()
            .map(|(j, (i, _))| (i, vx + j as i16 * 14, vy))
            .collect();
    }
    let mut y = vy;
    list.iter()
        .enumerate()
        .map(|(i, c)| {
            let pos = (i, vx, y);
            y += if c.up { 15 } else { 4 };
            pos
        })
        .collect()
}
fn hit(s: &Snapshot, x: i16, y: i16) -> Option<(usize, Option<usize>)> {
    for col in 0..13 {
        let (cx, cy) = origin(col);
        let mut pos = cards(s, col);
        pos.reverse();
        for (i, px, py) in pos {
            if x >= px && x < px + CW && y >= py && y < py + CH {
                return Some((col, Some(i)));
            }
        }
        if x >= cx && x < cx + CW && y >= cy && y < cy + CH {
            return Some((col, None));
        }
    }
    None
}
pub fn run(root: &Path, seed: Option<u32>, deal: i32, smoke: bool) -> Result<()> {
    let menu = read_menu(root.join("messages/usa/SOL.RC"), "idmSol")?;
    let title_data = std::fs::read_to_string(root.join("messages/usa/SOL.RC"))?;
    let title = title_data
        .lines()
        .find(|l| l.trim_start().starts_with("idsAppName,"))
        .and_then(|l| l.split('"').nth(1))
        .ok_or("original Solitaire title")?;
    let assets = Assets::load(root)?;
    let make_seed = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(1)
    };
    let mut game = Game::new(seed.unwrap_or_else(make_seed), deal)?;
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let font = c.generate_id()?;
    let green = c
        .alloc_color(screen.default_colormap, 0, 0x8080, 0)?
        .reply()?
        .pixel;
    let white = screen.white_pixel;
    let black = screen.black_pixel;
    let gray = c
        .alloc_color(screen.default_colormap, 0xc0c0, 0xc0c0, 0xc0c0)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        screen.root,
        0,
        0,
        WIDTH,
        HEIGHT,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(green).event_mask(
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
    let pix = Pixmaps::new(&c, screen, &assets)?;
    let mut state = State::new(menu);
    let mut selection = None;
    let mut back = 0usize;
    let mut status = String::new();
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
    let text = |x: i16, y: i16, s: &str, fg: u32, bg: u32| -> Result<()> {
        c.change_gc(gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
        c.image_text8(win, gc, x, y, &s.as_bytes()[..s.len().min(200)])?;
        Ok(())
    };
    let copy = |p: u32, x: i16, y: i16| -> Result<()> {
        c.copy_area(p, win, gc, 0, 0, x, y, CW as u16, CH as u16)?;
        Ok(())
    };
    let draw = |g: &Game,
                state: &State,
                selection: Option<(usize, usize)>,
                back: usize,
                status: &str|
     -> Result<()> {
        let s = g.snapshot();
        fill(0, 0, WIDTH, HEIGHT, green)?;
        for col in 0..13 {
            let (x, y) = origin(col);
            let cs = &s.columns[col];
            if cs.is_empty() {
                if col == 0 {
                    copy(
                        if s.columns[1].is_empty() {
                            pix.empty
                        } else {
                            pix.recycle
                        },
                        x,
                        y,
                    )?;
                } else if col != 1 {
                    copy(pix.ghost, x, y)?;
                }
                continue;
            }
            for (i, px, py) in cards(&s, col) {
                let card = cs[i];
                let p = if card.up {
                    pix.faces[card.id as usize]
                } else {
                    pix.backs[back]
                };
                copy(p, px, py)?;
                if selection == Some((col, i)) {
                    c.change_gc(gc, &ChangeGCAux::new().foreground(white))?;
                    c.poly_rectangle(
                        win,
                        gc,
                        &[Rectangle {
                            x: px - 1,
                            y: py - 1,
                            width: CW as u16 + 1,
                            height: CH as u16 + 1,
                        }],
                    )?;
                }
            }
        }
        fill(0, 0, WIDTH, BAR_H, gray)?;
        for r in state.bars() {
            text(r.area.x + 4, 17, &r.label, black, gray)?;
        }
        for m in state.panels() {
            for r in m {
                fill(r.area.x, r.area.y, r.area.w, r.area.h, gray)?;
                if r.separator {
                    fill(
                        r.area.x + 4,
                        r.area.y + 3,
                        r.area.w.saturating_sub(8),
                        1,
                        black,
                    )?;
                } else {
                    text(r.area.x + 4, r.area.y + 17, &r.label, black, gray)?;
                }
            }
        }
        fill(0, HEIGHT as i16 - 22, WIDTH, 22, gray)?;
        let msg = if s.won {
            "You won!".to_string()
        } else {
            format!(
                "Stock: {}   Waste: {}  Draw {}  {}",
                s.columns[0].len(),
                s.columns[1].len(),
                g.deal_count(),
                status
            )
        };
        text(8, HEIGHT as i16 - 7, &msg, black, gray)?;
        c.flush()?;
        Ok(())
    };
    if smoke {
        draw(&game, &state, None, 0, "")?;
        let a = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, WIDTH, HEIGHT, u32::MAX)?
            .reply()?
            .data;
        if !game.stock() {
            return Err("original stock click failed".into());
        }
        draw(&game, &state, None, 0, "")?;
        let b = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, WIDTH, HEIGHT, u32::MAX)?
            .reply()?
            .data;
        if a == b || !game.snapshot().invariant() {
            return Err("original card display proof failed".into());
        }
        println!(
            "SOLITAIRE_ORIGINAL_X11_OK cards={} backs={} stock={} waste={} image_changed=true",
            pix.faces.len(),
            pix.backs.len(),
            game.snapshot().columns[0].len(),
            game.snapshot().columns[1].len()
        );
        return Ok(());
    }
    draw(&game, &state, selection, back, &status)?;
    println!("SOLITAIRE_UI_READY");
    std::io::Write::flush(&mut std::io::stdout())?;
    loop {
        draw(&game, &state, selection, back, &status)?;
        match c.wait_for_event()? {
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::KeyPress(e) => {
                let k = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                if k.contains(&0xff1b) {
                    selection = None;
                    state.close();
                }
                if k.contains(&0xffbf) {
                    game.reset(make_seed())?;
                    selection = None;
                }
            }
            Event::ButtonPress(e) => {
                let old = state.is_open();
                match state.click(e.event_x, e.event_y) {
                    Action::Command(cmd) => match cmd.as_str() {
                        "idsInitiate" => {
                            game.reset(make_seed())?;
                            selection = None;
                        }
                        "idsBacks" => {
                            back = (back + 1) % pix.backs.len();
                        }
                        "idsExit" => return Ok(()),
                        _ => {
                            status = format!("{cmd}: not ported");
                        }
                    },
                    Action::None if !old => {
                        let s = game.snapshot();
                        if let Some((col, card)) = hit(&s, e.event_x, e.event_y) {
                            if col == 0 {
                                selection = None;
                                game.stock();
                                status.clear();
                            } else if let Some((src, i)) = selection.take() {
                                if game.move_cards(src, i, col) {
                                    status = "Moved".into();
                                } else if let Some(i) = card {
                                    let c = s.columns[col][i];
                                    if c.up {
                                        selection = Some((col, i));
                                    } else {
                                        status = "Invalid move".into();
                                    }
                                }
                            } else if let Some(i) = card {
                                let c = s.columns[col][i];
                                if !c.up && col >= 6 && i + 1 == s.columns[col].len() {
                                    game.flip(col);
                                } else if c.up && (col >= 6 || i + 1 == s.columns[col].len()) {
                                    selection = Some((col, i));
                                }
                            }
                            let s = game.snapshot();
                            println!(
                                "SOLITAIRE_STATE stock={} waste={} won={} foundation={} up_tableau={}",
                                s.columns[0].len(),
                                s.columns[1].len(),
                                s.won,
                                s.columns[2..6].iter().map(Vec::len).sum::<usize>(),
                                s.columns[6..].iter().flatten().filter(|c| c.up).count()
                            );
                        } else {
                            selection = None;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
