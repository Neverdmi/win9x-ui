//! Native Rust task list state and resource command dispatch.
use std::sync::Mutex;
use win31_linux::abi::Defines;

pub const WM_INITDIALOG: u16 = 0x0110;
pub const WM_COMMAND: u16 = 0x0111;
pub const WM_CLOSE: u16 = 0x0010;
pub const WM_ACTIVATEAPP: u16 = 0x001c;
pub const DOUBLE_CLICK: i32 = 2 << 16;

#[derive(Debug, Clone)]
pub struct Ids {
    pub list: u16,
    pub end: u16,
    pub cascade: u16,
    pub tile: u16,
    pub icons: u16,
}
impl Ids {
    pub fn read(defs: &Defines) -> Option<Self> {
        Some(Self {
            list: defs.resolve("IDD_TASKLISTBOX")?,
            end: defs.resolve("IDD_TERMINATE")?,
            cascade: defs.resolve("IDD_CASCADE")?,
            tile: defs.resolve("IDD_TILE")?,
            icons: defs.resolve("IDD_ARRANGEICONS")?,
        })
    }
}
#[derive(Debug, Clone)]
pub struct Window {
    pub handle: u16,
    pub xid: u32,
    pub title: String,
    pub owner: u16,
    pub visible: bool,
    pub valid: bool,
    pub disabled: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Focus(u16),
    Close(u16),
    Cascade,
    Tile { horizontal: bool },
    ArrangeIcons,
    Beep,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub window: u16,
}
#[repr(C)]
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[derive(Debug)]
pub struct Host {
    pub ids: Ids,
    pub windows: Vec<Window>,
    pub entries: Vec<Entry>,
    pub selection: Option<usize>,
    pub dialog: Rect,
    pub screen: (i32, i32),
    pub topmost: bool,
    pub hidden: bool,
    pub shift: bool,
    pub done: Option<bool>,
    pub actions: Vec<Action>,
    pub posted: Vec<(u16, u16, i32)>,
}
impl Host {
    pub fn new(ids: Ids, windows: Vec<Window>, dialog: Rect, screen: (i32, i32)) -> Self {
        Self {
            ids,
            windows,
            entries: Vec::new(),
            selection: None,
            dialog,
            screen,
            topmost: false,
            hidden: false,
            shift: false,
            done: None,
            actions: Vec::new(),
            posted: Vec::new(),
        }
    }
    fn record(&self, h: u16) -> Option<&Window> {
        self.windows.iter().find(|w| w.handle == h)
    }
}
static HOST: Mutex<Option<Host>> = Mutex::new(None);
pub fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    f(HOST.lock().unwrap().as_mut().expect("host initialized"))
}
pub fn start(host: Host) {
    *HOST.lock().unwrap() = Some(host);
    dispatch(WM_INITDIALOG, 0, 0);
}
/// Only explicit user actions generate focus or cooperative close requests.
pub fn dispatch(msg: u16, wp: u16, lp: i32) {
    with(|h| match msg {
        WM_INITDIALOG => {
            h.entries = h
                .windows
                .iter()
                .filter(|w| w.owner == 0 && w.valid && w.visible && !w.title.is_empty())
                .map(|w| Entry {
                    text: w.title.clone(),
                    window: w.handle,
                })
                .collect();
            h.selection = (!h.entries.is_empty()).then_some(0);
            let width = h.dialog.right - h.dialog.left;
            let height = h.dialog.bottom - h.dialog.top;
            let x = ((h.screen.0 - width) / 2).max(0);
            let y = ((h.screen.1 - height) / 2).max(0);
            h.dialog = Rect {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            h.topmost = true;
        }
        WM_ACTIVATEAPP if wp == 0 => h.posted.push((WM_COMMAND, 2, 0)),
        WM_CLOSE => h.done = Some(false),
        WM_COMMAND => {
            if h.done.is_some() {
                return;
            }
            if wp == 2 {
                h.done = Some(false);
                return;
            }
            if wp == h.ids.cascade {
                h.actions.push(Action::Cascade);
                h.done = Some(true);
                return;
            }
            if wp == h.ids.tile {
                h.actions.push(Action::Tile {
                    horizontal: h.shift,
                });
                h.done = Some(true);
                return;
            }
            if wp == h.ids.icons {
                h.actions.push(Action::ArrangeIcons);
                h.done = Some(true);
                return;
            }
            if wp != 1 && wp != h.ids.end && !(wp == h.ids.list && lp == DOUBLE_CLICK) {
                return;
            }
            let selected = h.selection.and_then(|i| h.entries.get(i)).map(|e| e.window);
            let Some(w) = selected.and_then(|id| h.record(id)).filter(|w| w.valid) else {
                h.actions.push(Action::Beep);
                h.done = Some(false);
                return;
            };
            let selected = w.handle;
            let disabled = w.disabled;
            let focus = h
                .windows
                .iter()
                .rev()
                .find(|w| w.owner == selected && w.visible && w.valid)
                .map(|w| w.handle)
                .unwrap_or(selected);
            let terminate = wp == h.ids.end;
            if terminate && disabled {
                h.actions.push(Action::Beep);
            }
            h.actions.push(Action::Focus(focus));
            if terminate && !disabled {
                h.actions.push(Action::Close(selected));
            }
            h.done = Some(terminate && !disabled);
        }
        _ => {}
    });
}
pub fn drain_posted() {
    let posted = with(|s| std::mem::take(&mut s.posted));
    for (msg, wp, lp) in posted {
        dispatch(msg, wp, lp);
    }
}
