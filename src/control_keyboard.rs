//! Native Rust keyboard settings model; the UI consumes the historical dialog resource.
use std::{cell::RefCell, collections::BTreeMap};
use win31_linux::abi::Defines;

pub const IDOK: u16 = 1;
pub const IDCANCEL: u16 = 2;
pub const SB_LINEUP: u16 = 0;
pub const SB_LINEDOWN: u16 = 1;
pub const SB_PAGEUP: u16 = 2;
pub const SB_PAGEDOWN: u16 = 3;
pub const SB_THUMBPOSITION: u16 = 4;
pub const SB_TOP: u16 = 6;
pub const SB_BOTTOM: u16 = 7;
pub const SB_ENDSCROLL: u16 = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub speed: u16,
    pub delay: u16,
}
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub speed: u16,
    pub delay: u16,
    pub edit: u16,
    pub help: u16,
}
impl Ids {
    pub fn read(defs: &Defines) -> Option<Self> {
        let ids = Self {
            speed: defs.resolve("KSPEED_SCROLL")?,
            delay: defs.resolve("KDELAY_SCROLL")?,
            edit: defs.resolve("KSPEED_EDIT")?,
            help: defs.resolve("IDD_HELP")?,
        };
        let values = [ids.speed, ids.delay, ids.edit, ids.help];
        if values
            .iter()
            .enumerate()
            .any(|(i, id)| *id <= IDCANCEL || values[..i].contains(id))
        {
            return None;
        }
        Some(ids)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Scroll {
    pub min: i32,
    pub max: i32,
    pub position: i32,
}
#[derive(Clone, Debug)]
pub struct Host {
    pub ids: Ids,
    pub initial: Settings,
    pub live: Settings,
    pub persisted: Settings,
    pub scroll: BTreeMap<u16, Scroll>,
    pub text: String,
    pub closed: bool,
    pub help: u32,
    pub notifications: u32,
    pub unavailable_message: bool,
    pub errors: Vec<String>,
    pub busy: bool,
}
thread_local! { static HOST: RefCell<Option<Host>> = const { RefCell::new(None) }; }
fn host<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(|h| f(h.as_mut().expect("valid initialized host")))
}

pub fn init(ids: Ids, initial: Settings, available: bool) -> Host {
    assert!(initial.speed <= 31 && initial.delay <= 3);
    let scroll = if available {
        BTreeMap::from([
            (
                ids.speed,
                Scroll {
                    min: 0,
                    max: 31,
                    position: i32::from(initial.speed),
                },
            ),
            (
                ids.delay,
                Scroll {
                    min: 0,
                    max: 3,
                    position: i32::from(3 - initial.delay),
                },
            ),
        ])
    } else {
        BTreeMap::new()
    };
    let state = Host {
        ids,
        initial,
        live: initial,
        persisted: initial,
        scroll,
        text: String::new(),
        closed: !available,
        help: 0,
        notifications: 0,
        unavailable_message: !available,
        errors: vec![],
        busy: false,
    };
    HOST.with_borrow_mut(|h| *h = Some(state.clone()));
    state
}
pub fn snapshot() -> Host {
    host(|h| h.clone())
}
pub fn edit_text(new_text: String) {
    host(|h| {
        if new_text.len() <= 120 && !h.closed {
            h.text = new_text;
        }
    });
}
fn settings(h: &Host) -> Settings {
    Settings {
        speed: h.scroll[&h.ids.speed].position as u16,
        delay: 3 - h.scroll[&h.ids.delay].position as u16,
    }
}
pub fn scroll(id: u16, verb: u16, pos: u16) -> Result<Host, String> {
    host(|h| {
        if h.closed {
            return Err("keyboard applet closed".into());
        }
        let r = h.scroll.get_mut(&id).ok_or("invalid scroll id")?;
        let page = if id == h.ids.speed { 8 } else { 1 };
        let next = match verb {
            SB_LINEUP => r.position - 1,
            SB_LINEDOWN => r.position + 1,
            SB_PAGEUP => r.position - page,
            SB_PAGEDOWN => r.position + page,
            SB_THUMBPOSITION if (r.min..=r.max).contains(&i32::from(pos)) => i32::from(pos),
            SB_TOP => r.min,
            SB_BOTTOM => r.max,
            SB_ENDSCROLL => r.position,
            _ => return Err("invalid scroll action".into()),
        };
        r.position = next.clamp(r.min, r.max);
        if verb == SB_ENDSCROLL {
            h.live = settings(h);
            h.text.clear();
        }
        Ok(h.clone())
    })
}
pub fn command(id: u16) -> Result<Host, String> {
    host(|h| {
        if h.closed {
            return Err("keyboard applet closed".into());
        }
        match id {
            IDOK => {
                h.live = settings(h);
                h.persisted = h.live;
                h.notifications += 1;
                h.closed = true;
            }
            IDCANCEL => {
                h.live = h.initial;
                h.closed = true;
            }
            id if id == h.ids.help => h.help += 1,
            _ => return Err("invalid keyboard applet command".into()),
        }
        Ok(h.clone())
    })
}

pub fn proof(ids: Ids) -> Result<(), String> {
    let initial = Settings {
        speed: 10,
        delay: 2,
    };
    let mut h = init(ids, initial, true);
    if h.scroll[&ids.speed].position != 10 || h.scroll[&ids.delay].position != 1 || h.closed {
        return Err(format!("init: {h:?}"));
    }
    edit_text("local test".into());
    h = scroll(ids.speed, SB_PAGEUP, 0)?;
    if h.scroll[&ids.speed].position != 2 {
        return Err(format!("page up: {h:?}"));
    }
    h = scroll(ids.speed, SB_BOTTOM, 0)?;
    if h.scroll[&ids.speed].position != 31 {
        return Err(format!("bottom: {h:?}"));
    }
    h = scroll(ids.speed, SB_TOP, 0)?;
    if h.scroll[&ids.speed].position != 0 {
        return Err(format!("top: {h:?}"));
    }
    h = scroll(ids.speed, SB_LINEUP, 0)?;
    if h.scroll[&ids.speed].position != 0 {
        return Err(format!("clamp: {h:?}"));
    }
    scroll(ids.speed, SB_THUMBPOSITION, 25)?;
    h = scroll(ids.speed, SB_ENDSCROLL, 0)?;
    if h.live.speed != 25 || h.persisted != initial || !h.text.is_empty() {
        return Err(format!("preview: {h:?}"));
    }
    scroll(ids.delay, SB_THUMBPOSITION, 3)?;
    h = scroll(ids.delay, SB_ENDSCROLL, 0)?;
    if h.live.delay != 0 {
        return Err(format!("delay: {h:?}"));
    }
    h = command(ids.help)?;
    if h.help != 1 {
        return Err(format!("help: {h:?}"));
    }
    h = command(IDCANCEL)?;
    if h.live != initial || h.persisted != initial || !h.closed || !h.errors.is_empty() || h.busy {
        return Err(format!("cancel: {h:?}"));
    }
    init(ids, initial, true);
    scroll(ids.speed, SB_THUMBPOSITION, 17)?;
    scroll(ids.delay, SB_THUMBPOSITION, 2)?;
    h = command(IDOK)?;
    if h.persisted
        != (Settings {
            speed: 17,
            delay: 1,
        })
        || h.persisted != h.live
        || h.notifications != 1
        || !h.closed
        || !h.errors.is_empty()
        || h.busy
    {
        return Err(format!("commit: {h:?}"));
    }
    h = init(ids, initial, false);
    if !h.closed || !h.unavailable_message || h.busy || !h.errors.is_empty() {
        return Err(format!("unsupported: {h:?}"));
    }
    Ok(())
}
