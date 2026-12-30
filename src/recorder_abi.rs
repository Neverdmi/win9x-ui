//! Native Rust in-window Recorder lifecycle. Records only an explicit fixed
//! color sequence; there are no device listeners, hooks, or OS event injection.
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScratchEvent {
    Red,
    Green,
    Blue,
}
const FIXTURE: [ScratchEvent; 3] = [ScratchEvent::Red, ScratchEvent::Green, ScratchEvent::Blue];
const MAX_MACROS: usize = 16;
const MACRO_FLAGS: u16 = 0x110; // UI's fixture modifier flag and base record flag.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroInfo {
    pub id: u8,
    pub flags: u16,
    pub count: usize,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub recording: bool,
    pub changed: bool,
    pub pending_count: usize,
    pub macros: Vec<MacroInfo>,
    pub playback: Vec<ScratchEvent>,
    pub playing: bool,
    pub errors: Vec<u16>,
}
#[derive(Debug)]
struct Macro {
    id: u8,
    flags: u16,
    events: Vec<ScratchEvent>,
}
#[derive(Default)]
struct Session {
    pending: Option<Vec<ScratchEvent>>,
    macros: Vec<Macro>,
    play_log: Vec<ScratchEvent>,
    errors: Vec<u16>,
    allocation_failure: bool,
    stop_failure: bool,
    changed: bool,
    playing: bool,
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    f(SESSION
        .lock()
        .expect("recorder state lock")
        .as_mut()
        .expect("recorder initialized"))
}

pub fn prime() {
    *SESSION.lock().expect("recorder state lock") = Some(Session::default());
}
pub fn snapshot() -> Snapshot {
    with(|s| Snapshot {
        recording: s.pending.is_some(),
        changed: s.changed,
        pending_count: s.pending.as_ref().map_or(0, Vec::len),
        macros: s
            .macros
            .iter()
            .map(|m| MacroInfo {
                id: m.id,
                flags: m.flags,
                count: m.events.len(),
            })
            .collect(),
        playback: s.play_log.clone(),
        playing: s.playing,
        errors: s.errors.clone(),
    })
}
pub fn begin() -> bool {
    with(|s| {
        if s.pending.is_some() || s.macros.len() >= MAX_MACROS {
            return false;
        }
        let mut pending = Vec::new();
        if s.allocation_failure || pending.try_reserve_exact(FIXTURE.len()).is_err() {
            s.errors.push(2000);
            return false;
        }
        pending.extend(FIXTURE);
        s.pending = Some(pending);
        true
    })
}
pub fn end(keep: bool) {
    with(|s| {
        let Some(events) = s.pending.take() else {
            return;
        };
        if s.stop_failure {
            s.errors.push(2000);
            return;
        }
        if !keep {
            return;
        }
        if s.macros.try_reserve(1).is_err() {
            s.errors.push(2000);
            return;
        }
        let id = (s.macros.len() + 1) as u8;
        s.macros.push(Macro {
            id,
            flags: MACRO_FLAGS,
            events,
        });
        s.changed = true;
    });
}
pub fn play(index: usize) -> bool {
    with(|s| {
        if s.pending.is_some() {
            return false;
        }
        let Some(m) = s.macros.get(index) else {
            return false;
        };
        s.play_log.clone_from(&m.events);
        s.playing = true;
        true
    })
}
pub fn stop() {
    with(|s| s.playing = false);
}
pub fn new_file() {
    with(|s| {
        s.pending = None;
        s.playing = false;
        s.macros.clear();
        s.play_log.clear();
        s.changed = false;
    });
}
pub fn fail_allocate(flag: bool) {
    with(|s| s.allocation_failure = flag);
}
pub fn fail_stop(flag: bool) {
    with(|s| s.stop_failure = flag);
}
