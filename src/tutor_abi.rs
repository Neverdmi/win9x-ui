//! Native Rust tutorial Contents/Instructions state machine; resource IDs drive routes.
use std::{cell::RefCell, collections::BTreeMap};
use win31_linux::abi::Defines;
#[derive(Clone, Debug, Default)]
pub struct State {
    pub result: Option<i32>,
    pub fonts: u16,
    pub released: u16,
    pub hints: Vec<u16>,
    pub cues: Vec<u16>,
    pub bitmap: Option<u16>,
    pub cue_removed: u16,
}
thread_local! {static HOST:RefCell<State>=RefCell::new(State::default());}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    HOST.with_borrow_mut(f)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Menu,
    Instructions,
}
#[derive(Clone)]
struct Resources {
    routes: BTreeMap<u16, u16>,
    menu_cue: u16,
    instruction_error: u16,
    instruction_text_error: u16,
    esc_bitmap: u16,
}
thread_local! {static RESOURCES:RefCell<Option<Resources>>=const{RefCell::new(None)};}
fn resources() -> Resources {
    RESOURCES.with_borrow(|r| r.as_ref().expect("tutorial resources loaded").clone())
}
pub fn configure(dialog: &Defines, menu: &Defines, help: &Defines) -> Result<(), String> {
    let routes = ROUTES
        .iter()
        .map(|(a, b)| Ok((dialog.resolve(a).ok_or(*a)?, menu.resolve(b).ok_or(*b)?)))
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let data = Resources {
        routes,
        menu_cue: help.resolve("IDS_MENU_ERROR").ok_or("menu cue")?,
        instruction_error: help
            .resolve("IDS_INSTRUCTION_ERROR")
            .ok_or("instruction cue")?,
        instruction_text_error: help
            .resolve("IDS_INSTRUCTION_TXT_ERROR")
            .ok_or("instruction text cue")?,
        esc_bitmap: help.resolve("IDH_BMP_ESC_KEY").ok_or("escape bitmap")?,
    };
    RESOURCES.with_borrow_mut(|r| *r = Some(data));
    Ok(())
}
pub fn state() -> State {
    with(|h| h.clone())
}
pub fn init(mode: Mode) -> State {
    let r = resources();
    with(|h| {
        *h = State {
            fonts: 2,
            bitmap: if mode == Mode::Instructions {
                Some(r.esc_bitmap)
            } else {
                None
            },
            ..State::default()
        }
    });
    state()
}
pub fn click(mode: Mode, id: u16) -> State {
    let r = resources();
    with(|h| match mode {
        Mode::Menu => {
            if id == 2 || r.routes.contains_key(&id) {
                h.result = Some(r.routes.get(&id).copied().map(i32::from).unwrap_or(0));
                h.cue_removed += 1;
            }
        }
        Mode::Instructions => {
            if id == 2 {
                h.result = Some(1);
                h.released = h.fonts + u16::from(h.bitmap.is_some());
            } else {
                h.hints.push(r.instruction_error);
            }
        }
    });
    state()
}
pub fn blank(mode: Mode) -> State {
    let r = resources();
    with(|h| match mode {
        Mode::Menu => {
            if h.cues.is_empty() {
                h.cues.push(r.menu_cue);
            }
        }
        Mode::Instructions => h.hints.push(r.instruction_text_error),
    });
    state()
}
pub const ROUTES: [(&str, &str); 10] = [
    ("ID_RESTART", "CHG_RESTART"),
    ("ID_START", "CHG_MENU_GROUP_INTRO"),
    ("ID_MOVE", "CHG_MENU_MAX_INTRO"),
    ("ID_MENUS", "CHG_MENU_MENU_INTRO"),
    ("ID_DIALOG_BOXES", "CHG_MENU_DLG_CONTROLS_INTRO"),
    ("ID_SWITCH", "CHG_MENU_FOCUS_INTRO"),
    ("ID_CLOSE", "CHG_MENU_CLOSING_INTRO"),
    ("ID_EXIT", "CHG_MENU_EXIT_TUTORIAL"),
    ("ID_INSTRUCTIONS", "CHG_MENU_INSTRUCTIONS"),
    ("IDD_MOUSE_LESSONS", "CHG_MENU_MOUSE_INTRO"),
];
pub fn proof(dialog: &Defines, menu: &Defines, help: &Defines) -> Result<(), String> {
    configure(dialog, menu, help)?;
    for (k, v) in ROUTES {
        let id = dialog.resolve(k).ok_or(k)?;
        let expected = menu.resolve(v).ok_or(v)?;
        let h = init(Mode::Menu);
        if h.fonts != 2 {
            return Err("original menu init".into());
        }
        let h = blank(Mode::Menu);
        if h.cues != [help.resolve("IDS_MENU_ERROR").ok_or("cue")?] {
            return Err("original cue".into());
        }
        if blank(Mode::Menu).cues.len() != 1 {
            return Err("duplicate cue".into());
        }
        let h = click(Mode::Menu, id);
        if h.result != Some(i32::from(expected)) || h.cue_removed != 1 {
            return Err(format!("route {k} {h:?}"));
        }
    }
    init(Mode::Menu);
    if click(Mode::Menu, 2).result != Some(0) {
        return Err("cancel".into());
    }
    let h = init(Mode::Instructions);
    if h.bitmap != help.resolve("IDH_BMP_ESC_KEY") || h.fonts != 2 {
        return Err("instructions init".into());
    }
    let h = click(
        Mode::Instructions,
        dialog.resolve("IDBTN1").ok_or("instruction button")?,
    );
    if h.hints != [help.resolve("IDS_INSTRUCTION_ERROR").ok_or("hint")?] {
        return Err("instruction hint".into());
    }
    let h = blank(Mode::Instructions);
    if h.hints.last() != help.resolve("IDS_INSTRUCTION_TXT_ERROR").as_ref() {
        return Err("instruction blank hint".into());
    }
    let h = click(Mode::Instructions, 2);
    if h.result != Some(1) || h.released != 3 {
        return Err(format!("instruction cleanup {h:?}"));
    }
    Ok(())
}
