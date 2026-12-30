//! Independent native Rust Klondike rules with the historic card assets.
use std::{
    collections::BTreeMap,
    error::Error,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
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
/// Columns: stock, waste, four foundations, then seven tableau piles.
pub struct Game {
    deal: i32,
    columns: Vec<Vec<Card>>,
    repeats: i32,
}
impl Game {
    pub fn new(seed: u32, deal: i32) -> Result<Self> {
        if deal != 1 && deal != 3 {
            return Err("draw count must be 1 or 3".into());
        }
        let mut g = Self {
            deal,
            columns: vec![vec![]; 13],
            repeats: 0,
        };
        g.reset(seed)?;
        Ok(g)
    }
    pub fn reset(&mut self, seed: u32) -> Result<()> {
        self.columns = vec![vec![]; 13];
        self.repeats = 0;
        let mut rng = u64::from(seed); // SplitMix64, deterministic even for seed zero.
        let mut deck: Vec<u8> = (0..52).collect();
        for i in (1..deck.len()).rev() {
            rng = rng.wrapping_add(0x9e3779b97f4a7c15);
            let z = (rng ^ (rng >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            let j = ((z ^ (z >> 31)) % (i as u64 + 1)) as usize;
            deck.swap(i, j);
        }
        for row in 0..7 {
            for col in row..7 {
                self.columns[col + 6].push(Card {
                    id: deck.pop().unwrap(),
                    up: row == col,
                });
            }
        }
        self.columns[0] = deck.into_iter().map(|id| Card { id, up: false }).collect();
        if !self.snapshot().invariant() {
            return Err("card invariant".into());
        }
        Ok(())
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            columns: self.columns.clone(),
            won: self.columns[2..6].iter().all(|c| c.len() == 13),
            repeats: self.repeats,
        }
    }
    pub fn stock(&mut self) -> bool {
        if self.columns[0].is_empty() {
            if self.columns[1].is_empty() {
                return false;
            }
            self.columns[0] = self.columns[1]
                .drain(..)
                .rev()
                .map(|mut c| {
                    c.up = false;
                    c
                })
                .collect();
            self.repeats = self.repeats.saturating_add(1);
        } else {
            for _ in 0..self.deal {
                if let Some(mut c) = self.columns[0].pop() {
                    c.up = true;
                    self.columns[1].push(c);
                } else {
                    break;
                }
            }
        }
        true
    }
    pub fn flip(&mut self, col: usize) -> bool {
        if !(6..13).contains(&col) {
            return false;
        }
        if let Some(c) = self.columns[col].last_mut() {
            if !c.up {
                c.up = true;
                return true;
            }
        }
        false
    }
    fn rank(c: Card) -> u8 {
        c.id / 4
    }
    fn suit(c: Card) -> u8 {
        c.id % 4
    }
    fn red(c: Card) -> bool {
        matches!(Self::suit(c), 1 | 2)
    }
    fn descending(a: Card, b: Card) -> bool {
        Self::rank(a) == Self::rank(b) + 1 && Self::red(a) != Self::red(b)
    }
    pub fn move_cards(&mut self, src: usize, i: usize, dst: usize) -> bool {
        if src == dst || src == 0 || dst < 2 || src >= 13 || dst >= 13 {
            return false;
        }
        let source = &self.columns[src];
        let Some(moving) = source.get(i..).filter(|m| !m.is_empty()) else {
            return false;
        };
        if moving.iter().any(|c| !c.up)
            || (src < 6 && moving.len() != 1)
            || moving.windows(2).any(|p| !Self::descending(p[0], p[1]))
        {
            return false;
        }
        let c = moving[0];
        let target = &self.columns[dst];
        let legal = if dst < 6 {
            moving.len() == 1
                && match target.last() {
                    Some(&top) => {
                        Self::suit(top) == Self::suit(c) && Self::rank(top) + 1 == Self::rank(c)
                    }
                    None => Self::rank(c) == 0,
                }
        } else {
            match target.last() {
                Some(&top) => top.up && Self::descending(top, c),
                None => Self::rank(c) == 12,
            }
        };
        if !legal {
            return false;
        }
        let moving = self.columns[src].split_off(i);
        self.columns[dst].extend(moving);
        true
    }
    pub fn deal_count(&self) -> i32 {
        self.deal
    }
    fn fixture_tableau(&mut self) {
        self.columns = vec![vec![]; 13];
        self.columns[6].push(Card { id: 48, up: true }); // black king
        self.columns[7].push(Card { id: 49, up: true }); // red king rejects red queen
        self.columns[10].push(Card { id: 45, up: true });
        self.columns[0] = (0..52)
            .filter(|id| ![48, 49, 45].contains(id))
            .map(|id| Card { id, up: false })
            .collect();
    }
    fn fixture_winnable(&mut self) {
        self.columns = vec![vec![]; 13];
        for suit in 0..4 {
            self.columns[2 + suit].extend((0..12).map(|rank| Card {
                id: (rank * 4 + suit) as u8,
                up: true,
            }));
            self.columns[6 + suit].push(Card {
                id: (48 + suit) as u8,
                up: true,
            });
        }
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
    g.fixture_tableau();
    assert!(g.snapshot().invariant());
    assert!(!g.move_cards(10, 0, 7));
    assert!(g.move_cards(10, 0, 6));
    assert!(g.snapshot().invariant());
    assert_eq!(g.snapshot().columns[6].len(), 2);
    g.fixture_winnable();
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
    println!("SOLITAIRE_RUST_RULES_OK deal52 stock3 recycle tableau_invalid_valid foundation_invalid_valid won52 stock1");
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
    let (mut actual_w, mut actual_h) = (WIDTH, HEIGHT);
    let canvas = ClassicCanvas::new(&c, screen.root, screen.root_depth, WIDTH, HEIGHT)?;
    set_minimum_size(&c, win, WIDTH / 2, HEIGHT / 2)?;
    c.map_window(win)?.check()?;
    let pix = Pixmaps::new(&c, screen, &assets)?;
    let mut state = State::new(menu);
    let mut selection = None;
    let mut back = 0usize;
    let mut status = String::new();
    let draw = |g: &Game,
                state: &State,
                selection: Option<(usize, usize)>,
                back: usize,
                status: &str,
                actual_w: u16,
                actual_h: u16|
     -> Result<()> {
        let drawable = canvas.drawable();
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
        let text = |x: i16, y: i16, s: &str, fg: u32, bg: u32| -> Result<()> {
            c.change_gc(gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
            c.image_text8(drawable, gc, x, y, &s.as_bytes()[..s.len().min(200)])?;
            Ok(())
        };
        let copy = |p: u32, x: i16, y: i16| -> Result<()> {
            c.copy_area(p, drawable, gc, 0, 0, x, y, CW as u16, CH as u16)?;
            Ok(())
        };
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
                        drawable,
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
        canvas.present(&c, win, gc, actual_w, actual_h, green)?;
        Ok(())
    };
    if smoke {
        draw(&game, &state, None, 0, "", actual_w, actual_h)?;
        let a = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, WIDTH, HEIGHT, u32::MAX)?
            .reply()?
            .data;
        if !game.stock() {
            return Err("original stock click failed".into());
        }
        draw(&game, &state, None, 0, "", actual_w, actual_h)?;
        let b = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, WIDTH, HEIGHT, u32::MAX)?
            .reply()?
            .data;
        if a == b || !game.snapshot().invariant() {
            return Err("original card display proof failed".into());
        }
        println!(
            "SOLITAIRE_RUST_X11_OK cards={} backs={} stock={} waste={} image_changed=true",
            pix.faces.len(),
            pix.backs.len(),
            game.snapshot().columns[0].len(),
            game.snapshot().columns[1].len()
        );
        return Ok(());
    }
    draw(&game, &state, selection, back, &status, actual_w, actual_h)?;
    println!("SOLITAIRE_UI_READY");
    std::io::Write::flush(&mut std::io::stdout())?;
    loop {
        draw(&game, &state, selection, back, &status, actual_w, actual_h)?;
        match c.wait_for_event()? {
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::ConfigureNotify(e) if e.window == win => {
                actual_w = e.width;
                actual_h = e.height;
            }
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
                let Some((click_x, click_y)) = canvas
                    .viewport(actual_w, actual_h)
                    .logical(e.event_x, e.event_y)
                else {
                    state.close();
                    selection = None;
                    continue;
                };
                let old = state.is_open();
                match state.click(click_x, click_y) {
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
                        if let Some((col, card)) = hit(&s, click_x, click_y) {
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
