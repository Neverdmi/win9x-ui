use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const DEFAULTS: [(&str, &str); 8] = [
    ("close", "Alt+F4"),
    ("cycle", "Alt+Tab"),
    ("maximize", "Super+Up"),
    ("minimize", "Super+Down"),
    ("terminal", "Super+Return"),
    ("settings", "Super+s"),
    ("files", "Super+e"),
    ("tasks", "Ctrl+Shift+Escape"),
];

pub fn call(exe: &str, args: &[&str], seconds: u64) -> Result<String, String> {
    let mut child = Command::new(exe)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| format!("{exe} unavailable"))?;
    let pipe = child.stdout.take().ok_or("stdout unavailable")?;
    let reader = thread::spawn(move || {
        let mut data = Vec::new();
        pipe.take(32769).read_to_end(&mut data).map(|_| data)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < Duration::from_secs(seconds) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{exe} timed out"));
            }
        }
    };
    let data = reader
        .join()
        .map_err(|_| "read failed")?
        .map_err(|_| "read failed")?;
    if !status.success() || data.len() > 32768 {
        return Err(format!("{exe} failed"));
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}
pub fn split_nm(line: &str) -> Vec<String> {
    let mut result = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            result.last_mut().unwrap().push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ':' {
            result.push(String::new());
        } else {
            result.last_mut().unwrap().push(c);
        }
    }
    result
}
pub fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
pub fn network_devices(raw: &str) -> Vec<Vec<String>> {
    raw.lines().map(split_nm).filter(|v| v.len() == 4).collect()
}
pub fn profiles(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .map(split_nm)
        .filter(|v| {
            v.len() == 3 && uuid(&v[0]) && matches!(v[1].as_str(), "wifi" | "802-11-wireless")
        })
        .map(|v| (v[0].clone(), v[2].clone()))
        .collect()
}
pub fn display_modes(raw: &str) -> Vec<(String, String, bool)> {
    let mut output = None;
    let mut modes = Vec::new();
    for line in raw.lines() {
        let mut fields = line.split_whitespace();
        let Some(first) = fields.next() else { continue };
        if !line.starts_with(char::is_whitespace) {
            output = if fields.next() == Some("connected") && !first.starts_with('-') {
                Some(first.to_string())
            } else {
                None
            };
        } else if let Some(out) = &output {
            if first.chars().all(|c| c.is_ascii_digit() || c == 'x') && first.contains('x') {
                modes.push((out.clone(), first.into(), line.contains('*')));
            }
        }
    }
    modes
}
pub fn volume(raw: &str) -> Option<u32> {
    let start = raw.find('%')?;
    let digits: String = raw[..start]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.chars().rev().collect::<String>().parse().ok()
}
pub fn key(path: &str) -> Option<String> {
    let parts: Vec<_> = path.split('+').collect();
    if parts.len() < 2 {
        return None;
    }
    let (last, mods) = parts.split_last()?;
    let mut flags = [false; 4];
    let names = ["Ctrl", "Alt", "Shift", "Super"];
    for part in mods {
        let part = if part.eq_ignore_ascii_case("Control") {
            "Ctrl"
        } else {
            part
        };
        let i = names.iter().position(|n| n.eq_ignore_ascii_case(part))?;
        if flags[i] {
            return None;
        }
        flags[i] = true;
    }
    let named = [
        "Return", "Tab", "Escape", "Up", "Down", "Left", "Right", "Home", "End", "PageUp",
        "PageDown", "Insert", "Delete", "Space",
    ];
    let l = last.to_ascii_lowercase();
    let k = if l == "enter" {
        "Return".into()
    } else if l == "esc" {
        "Escape".into()
    } else if l == "pgup" {
        "PageUp".into()
    } else if l == "pgdn" {
        "PageDown".into()
    } else if last.len() == 1 && last.as_bytes()[0].is_ascii_alphanumeric() {
        l.clone()
    } else if let Some(n) = named.iter().find(|n| n.eq_ignore_ascii_case(last)) {
        n.to_string()
    } else if l
        .strip_prefix('f')
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|n| (1..=24).contains(&n))
    {
        format!("F{}", l[1..].parse::<u32>().ok()?)
    } else {
        return None;
    };
    Some(
        names
            .iter()
            .zip(flags)
            .filter_map(|(n, f)| f.then_some(*n))
            .chain(std::iter::once(k.as_str()))
            .collect::<Vec<_>>()
            .join("+"),
    )
}
pub fn keys_defaults() -> Vec<String> {
    DEFAULTS.iter().map(|(_, v)| v.to_string()).collect()
}
pub fn load_keys() -> Result<Vec<String>, String> {
    let path = config_path()?;
    let raw = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(keys_defaults()),
        Err(_) => return Err("Cannot read shortcuts".into()),
    };
    let mut values = keys_defaults();
    let mut seen = BTreeSet::new();
    for line in raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (a, v) = line.split_once('=').ok_or("Invalid shortcut file")?;
        let i = DEFAULTS
            .iter()
            .position(|(n, _)| *n == a)
            .ok_or("Unknown shortcut")?;
        if !seen.insert(i) {
            return Err("Duplicate shortcut action".into());
        }
        values[i] = key(v).ok_or("Invalid shortcut")?;
    }
    validate(&values)?;
    Ok(values)
}
fn validate(values: &[String]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for v in values {
        if !seen.insert(key(v).ok_or("Invalid key")?) {
            return Err("Shortcut already in use".into());
        }
    }
    Ok(())
}
fn config_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or("No user config directory")?;
    Ok(base.join("winui/keybindings.conf"))
}
pub fn save_keys(values: &[String]) -> Result<(), String> {
    validate(values)?;
    let path = config_path()?;
    let dir = path.parent().ok_or("Invalid path")?;
    fs::create_dir_all(dir).map_err(|_| "Cannot create config directory")?;
    let tmp = dir.join(format!(".keybindings.{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| "Cannot create temporary config")?;
    let result = (|| {
        for ((action, _), v) in DEFAULTS.iter().zip(values) {
            writeln!(f, "{action}={v}")?;
        }
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
        return Err("Cannot save shortcuts".into());
    }
    Ok(())
}
pub fn memory() -> Vec<String> {
    let raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let find = |name: &str| {
        raw.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .map(|v| v / 1024)
    };
    match (find("MemTotal:"), find("MemAvailable:")) {
        (Some(t), Some(a)) => vec![
            format!("Total RAM: {t} MiB"),
            format!("Available: {a} MiB"),
            format!("Used (total - available): {} MiB", t.saturating_sub(a)),
            "Whole Linux system, not just WinUI.".into(),
        ],
        _ => vec!["Memory information unavailable".into()],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(split_nm("wlan0:wifi:connected:My\\:Wifi")[3], "My:Wifi");
        assert_eq!(
            display_modes("Virtual-1 connected\n   1024x768 60.0*\n   800x600 60.0\n")[0],
            ("Virtual-1".into(), "1024x768".into(), true)
        );
        assert_eq!(volume("Volume: 123 / 52%"), Some(52));
        assert_eq!(key("shift+ALT+f4").as_deref(), Some("Alt+Shift+F4"));
        assert!(key("Alt+Alt+F4").is_none());
        let mut d = keys_defaults();
        d[1] = d[0].clone();
        assert!(validate(&d).is_err());
    }
}
