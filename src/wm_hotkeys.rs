//! New host window-manager shortcuts; no archive command execution.
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, GrabMode, ModMask},
    rust_connection::RustConnection,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Close,
    Cycle,
    Maximize,
    Minimize,
    Terminal,
    Settings,
    Files,
    Tasks,
}
impl Action {
    fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "close" => Some(Self::Close),
            "cycle" => Some(Self::Cycle),
            "maximize" => Some(Self::Maximize),
            "minimize" => Some(Self::Minimize),
            "terminal" => Some(Self::Terminal),
            "settings" => Some(Self::Settings),
            "files" => Some(Self::Files),
            "tasks" => Some(Self::Tasks),
            _ => None,
        }
    }
    fn launch(self) -> bool {
        matches!(
            self,
            Self::Terminal | Self::Settings | Self::Files | Self::Tasks
        )
    }
}
const SHIFT: u8 = 1;
const CTRL: u8 = 2;
const ALT: u8 = 4;
const SUPER: u8 = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Chord {
    mods: u8,
    sym: u32,
}
fn keysym(s: &str) -> Option<u32> {
    let k = s.to_ascii_lowercase();
    if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(u32::from(k.as_bytes()[0]));
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0xffbe + n - 1);
        }
    }
    Some(match k.as_str() {
        "return" | "enter" => 0xff0d,
        "tab" => 0xff09,
        "esc" | "escape" => 0xff1b,
        "up" => 0xff52,
        "down" => 0xff54,
        "left" => 0xff51,
        "right" => 0xff53,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" | "pgup" => 0xff55,
        "pagedown" | "pgdn" => 0xff56,
        "insert" => 0xff63,
        "delete" | "del" => 0xffff,
        "space" => 0x20,
        "backspace" => 0xff08,
        _ => return None,
    })
}
fn chord(s: &str) -> Result<Chord, String> {
    let parts: Vec<_> = s.split('+').map(str::trim).collect();
    if parts.len() < 2 || parts.len() > 5 {
        return Err("shortcut requires a modifier and one key".into());
    }
    let mut mods = 0;
    for &part in &parts[..parts.len() - 1] {
        let m = match part.to_ascii_lowercase().as_str() {
            "shift" => SHIFT,
            "ctrl" | "control" => CTRL,
            "alt" => ALT,
            "super" => SUPER,
            _ => return Err("unknown modifier".into()),
        };
        if mods & m != 0 {
            return Err("duplicate modifier".into());
        }
        mods |= m;
    }
    Ok(Chord {
        mods,
        sym: keysym(parts[parts.len() - 1]).ok_or("unknown key")?,
    })
}
fn defaults() -> BTreeMap<Action, Chord> {
    [
        (Action::Close, "Alt+F4"),
        (Action::Cycle, "Alt+Tab"),
        (Action::Maximize, "Super+Up"),
        (Action::Minimize, "Super+Down"),
        (Action::Terminal, "Super+Return"),
        (Action::Settings, "Super+s"),
        (Action::Files, "Super+e"),
        (Action::Tasks, "Ctrl+Shift+Escape"),
    ]
    .into_iter()
    .map(|(a, s)| (a, chord(s).unwrap()))
    .collect()
}
fn parse_config(text: &str) -> Result<BTreeMap<Action, Chord>, String> {
    if text.len() > 32768 || text.contains('\0') {
        return Err("keybindings file size/encoding".into());
    }
    let mut map = defaults();
    let mut seen = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (a, v) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: missing =", n + 1))?;
        let a = Action::parse(a.trim()).ok_or_else(|| format!("line {}: unknown action", n + 1))?;
        if !seen.insert(a) {
            return Err(format!("line {}: duplicate action", n + 1));
        }
        map.insert(
            a,
            chord(v.trim()).map_err(|e| format!("line {}: {e}", n + 1))?,
        );
    }
    let mut unique = BTreeSet::new();
    if map.values().any(|&c| !unique.insert(c)) {
        return Err("duplicate shortcut chord".into());
    }
    Ok(map)
}
pub fn config_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })
        .map(|p| p.join("winui").join("keybindings.conf"))
}
fn read_config() -> Result<BTreeMap<Action, Chord>, String> {
    let Some(path) = config_path() else {
        return Ok(defaults());
    };
    match fs::metadata(&path) {
        Ok(m) if m.is_file() && m.len() <= 32768 => {}
        Ok(_) => return Err("keybindings file too large or not regular".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(defaults()),
        Err(e) => return Err(e.to_string()),
    }
    parse_config(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}

#[derive(Default)]
pub struct Launches(BTreeMap<Action, Vec<String>>);
impl Launches {
    /// Optional local explicit launch map supplied by the private session.
    pub fn from_env() -> Result<Self, String> {
        let Some(path) = env::var_os("WINUI_LAUNCH_MAP") else {
            return Ok(Self::default());
        };
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err("WINUI_LAUNCH_MAP must be absolute".into());
        }
        let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > 32768 {
            return Err("invalid launch map".into());
        }
        let data = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut out = BTreeMap::new();
        for row in data.lines() {
            if row.trim().is_empty() || row.trim_start().starts_with('#') {
                continue;
            }
            let fields: Vec<_> = row.split('\t').collect();
            if fields.len() < 2
                || fields.len() > 128
                || fields
                    .iter()
                    .any(|a| a.is_empty() || a.contains('\0') || a.contains('\r'))
            {
                return Err("malformed launch map".into());
            }
            let action = Action::parse(fields[0])
                .filter(|a| a.launch())
                .ok_or("unsupported launcher action")?;
            let exe = Path::new(fields[1]);
            if !exe.is_absolute() || !exe.is_file() {
                return Err("launcher executable must be an absolute local file".into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if exe
                    .metadata()
                    .map_err(|e| e.to_string())?
                    .permissions()
                    .mode()
                    & 0o111
                    == 0
                {
                    return Err("launcher file is not executable".into());
                }
            }
            if out
                .insert(action, fields[1..].iter().map(|s| s.to_string()).collect())
                .is_some()
            {
                return Err("duplicate launcher action".into());
            }
        }
        Ok(Self(out))
    }
    pub fn launch(&self, a: Action, display: &str) -> Result<(), String> {
        let Some(argv) = self.0.get(&a) else {
            return Ok(());
        };
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .env("DISPLAY", display)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}
#[derive(Default)]
pub struct Hotkeys {
    by_key: BTreeMap<(u8, u16), Action>,
    ignored: u16,
}
fn compile(
    c: &RustConnection,
    cfg: &BTreeMap<Action, Chord>,
    launches: &Launches,
) -> Result<Hotkeys, String> {
    let s = c.setup();
    let first = s.min_keycode;
    let count = s
        .max_keycode
        .checked_sub(first)
        .and_then(|n| n.checked_add(1))
        .ok_or("invalid X11 keycode span")?;
    let mapping = c
        .get_keyboard_mapping(first, count)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    let width = usize::from(mapping.keysyms_per_keycode);
    if width == 0 {
        return Err("empty X11 keysym mapping".into());
    }
    let row = |key: u8| -> &[u32] {
        let i = usize::from(key.saturating_sub(first)) * width;
        mapping.keysyms.get(i..i + width).unwrap_or(&[])
    };
    let mods = c
        .get_modifier_mapping()
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    let mwidth = mods.keycodes.len() / 8;
    if mwidth == 0 || mods.keycodes.len() % 8 != 0 {
        return Err("invalid X11 modifier mapping".into());
    }
    let mask_for = |syms: &[u32]| -> u16 {
        let mut mask = 0;
        for slot in 0..8 {
            if mods.keycodes[slot * mwidth..(slot + 1) * mwidth]
                .iter()
                .copied()
                .filter(|&k| k != 0)
                .any(|k| row(k).iter().any(|s| syms.contains(s)))
            {
                mask |= 1 << slot;
            }
        }
        mask
    };
    let alt = mask_for(&[0xffe9, 0xffea]);
    let sup = mask_for(&[0xffeb, 0xffec]);
    let num = mask_for(&[0xff7f]);
    let scroll = mask_for(&[0xff14]);
    // CapsLock is standard bit 1. Only ignore lock bits which are not also
    // actual modifiers referenced by a configured shortcut.
    let ignored = (2 | num | scroll) & !(1 | 4 | alt | sup);
    let mut by_key = BTreeMap::new();
    for (&action, &chord) in cfg {
        if action.launch() && !launches.0.contains_key(&action) {
            continue;
        }
        if chord.mods & ALT != 0 && (alt == 0 || alt.count_ones() != 1) {
            return Err("Alt does not resolve to one X11 modifier".into());
        }
        if chord.mods & SUPER != 0 && (sup == 0 || sup.count_ones() != 1) {
            return Err("Super does not resolve to one X11 modifier".into());
        }
        let mut xmask = 0;
        if chord.mods & SHIFT != 0 {
            xmask |= 1;
        }
        if chord.mods & CTRL != 0 {
            xmask |= 4;
        }
        if chord.mods & ALT != 0 {
            xmask |= alt;
        }
        if chord.mods & SUPER != 0 {
            xmask |= sup;
        }
        if xmask.count_ones() != chord.mods.count_ones() {
            return Err("overlapping resolved X11 modifiers".into());
        }
        let key = (first..=s.max_keycode)
            .find(|&k| row(k).contains(&chord.sym))
            .ok_or("key is not mapped on this X11 display")?;
        if by_key.insert((key, xmask), action).is_some() {
            return Err("duplicate resolved X11 shortcut".into());
        }
    }
    Ok(Hotkeys { by_key, ignored })
}
impl Hotkeys {
    fn grab(&self, c: &RustConnection, root: u32) -> Result<(), String> {
        for &(k, m) in self.by_key.keys() {
            let mut extra = self.ignored;
            loop {
                c.grab_key(
                    false,
                    root,
                    ModMask::from(m | extra),
                    k,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map_err(|e| e.to_string())?
                .check()
                .map_err(|e| e.to_string())?;
                if extra == 0 {
                    break;
                }
                extra = (extra - 1) & self.ignored;
            }
        }
        c.flush().map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn load(c: &RustConnection, root: u32, launches: &Launches) -> Result<Self, String> {
        let ungrab = || -> Result<(), String> {
            c.ungrab_key(0, root, ModMask::ANY)
                .map_err(|e| e.to_string())?
                .check()
                .map_err(|e| e.to_string())
        };
        let wanted = read_config().and_then(|cfg| compile(c, &cfg, launches));
        ungrab()?;
        if let Ok(wanted) = wanted {
            if wanted.grab(c, root).is_ok() {
                return Ok(wanted);
            }
            eprintln!("keybindings: configured grab failed, falling back to defaults");
            ungrab()?;
        } else if let Err(e) = wanted {
            eprintln!("keybindings: {e}; using defaults");
        }
        let default = compile(c, &defaults(), launches)?;
        if let Err(e) = default.grab(c, root) {
            let _ = ungrab();
            return Err(e);
        }
        Ok(default)
    }
    pub fn action(&self, key: u8, state: u16) -> Option<Action> {
        self.by_key
            .get(&(key, (state & 255) & !self.ignored))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_parses_defaults_and_aliases() {
        let map = parse_config("# test\nclose=CTRL+Shift+Delete\ncycle=Alt+PageUp\n").unwrap();
        assert_eq!(
            map[&Action::Close],
            Chord {
                mods: CTRL | SHIFT,
                sym: 0xffff
            }
        );
        assert_eq!(map[&Action::Cycle].sym, 0xff55);
        assert_eq!(map[&Action::Maximize], defaults()[&Action::Maximize]);
    }
    #[test]
    fn invalid_duplicate_config_rejected() {
        for s in [
            "close=x",
            "close=Alt+Alt+F4",
            "bad=Alt+F4",
            "close=Alt+Tab",
            "close=Alt+F1\nclose=Alt+F2",
            "close=Alt+NoKey",
        ] {
            assert!(parse_config(s).is_err(), "{s}");
        }
    }
}
