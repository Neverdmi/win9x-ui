//! Native, process-local Print Manager scratch queue. No CUPS, device or
//! network access. The existing native X11 view uses the resource labels.
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub paused: i16,
    pub kind: i16,
    pub selected: i16,
    pub jobs: Vec<String>,
    pub priority: i16,
    pub alert: i16,
    pub time: bool,
    pub size: bool,
    pub closed: bool,
    pub deletions: usize,
    pub resets: usize,
    pub writes: usize,
    pub redraw: usize,
    pub refresh: usize,
}
static STATE: Mutex<Option<Snapshot>> = Mutex::new(None);
fn state<T>(f: impl FnOnce(&mut Snapshot) -> T) -> T {
    f(STATE
        .lock()
        .unwrap()
        .as_mut()
        .expect("scratch queue initialized"))
}
pub fn start() {
    *STATE.lock().unwrap() = Some(Snapshot {
        paused: 0,
        kind: 1,
        selected: -1,
        jobs: vec!["Example document A".into(), "Example document B".into()],
        priority: 1,
        alert: 100,
        time: false,
        size: false,
        closed: false,
        deletions: 0,
        resets: 0,
        writes: 0,
        redraw: 0,
        refresh: 0,
    });
}
pub fn select(line: i16) -> bool {
    state(|s| {
        if line < 0 || line as usize > s.jobs.len() || s.closed {
            return false;
        }
        s.selected = line - 1;
        true
    })
}
pub fn command(id: u16, confirm: bool) -> bool {
    state(|s| {
        if s.closed {
            return false;
        }
        match id {
            2 => {
                s.paused |= 1;
                s.redraw += 1;
            }
            3 => {
                s.paused &= !1;
                s.redraw += 1;
            }
            4 => {
                if !confirm || s.jobs.is_empty() {
                    return true;
                }
                // The current job is still retained while its asynchronous
                // abort is pending (the scratch host never drains it). A
                // waiting job, unlike the active document, can be removed now.
                if s.selected > 0 {
                    let i = s.selected as usize;
                    if i >= s.jobs.len() {
                        return false;
                    }
                    s.jobs.remove(i);
                    s.deletions += 1;
                    s.selected = -1;
                } else if s.selected == -1 {
                    s.deletions += s.jobs.len().saturating_sub(1);
                    s.jobs.truncate(1);
                    s.kind = -1;
                    s.paused = (s.paused & !1) | 2;
                    s.resets += 1;
                } else {
                    s.kind = -1;
                    s.paused = (s.paused & !1) | 2;
                    s.resets += 1;
                }
            }
            10..=12 => {
                s.priority = (id - 10) as i16;
                s.writes += 1;
            }
            25 => s.closed = true,
            51 => {
                s.time = !s.time;
                s.writes += 1;
                s.redraw += 1;
            }
            52 => {
                s.size = !s.size;
                s.writes += 1;
                s.redraw += 1;
            }
            54 => s.refresh += 1,
            100..=102 => {
                s.alert = id as i16;
                s.writes += 1;
            }
            _ => return false,
        }
        true
    })
}
pub fn snapshot() -> Snapshot {
    state(|s| s.clone())
}
