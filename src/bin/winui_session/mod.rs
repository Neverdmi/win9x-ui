use std::{
    fs::File,
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::fs::PermissionsExt},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const MAX: u64 = 262144;
const TERM: i32 = 15;
const INT: i32 = 2;
static STOP: AtomicBool = AtomicBool::new(false);

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    fn kill(pid: i32, sig: i32) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
}

extern "C" fn stop(_: i32) {
    STOP.store(true, Ordering::Relaxed);
}

fn stopping() -> bool {
    STOP.load(Ordering::Relaxed)
}

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn local_display(s: &str) -> bool {
    let Some(s) = s.strip_prefix(':') else {
        return false;
    };
    let mut parts = s.split('.');
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    parts.next().is_some_and(numeric) && parts.next().is_none_or(numeric) && parts.next().is_none()
}

fn load(path: &Path, bin_dir: &Path) -> io::Result<(Vec<String>, Vec<Vec<String>>)> {
    let bin_dir = bin_dir.canonicalize()?;
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(err("session.tsv too large"));
    }
    let data = std::str::from_utf8(&bytes).map_err(|_| err("session.tsv must be UTF-8"))?;
    let mut lines = data.split_terminator('\n');
    if lines.next() != Some("winui-session-v1") {
        return Err(err("unsupported session.tsv"));
    }
    let mut wm = None;
    let mut apps = vec![];
    for line in lines {
        let mut fields = line.split('\t');
        let kind = fields.next().unwrap_or_default();
        let args: Vec<String> = fields.map(str::to_owned).collect();
        if args.is_empty()
            || args.len() > 128
            || args
                .iter()
                .any(|a| a.is_empty() || a.contains(['\r', '\0']))
        {
            return Err(err("invalid session command"));
        }
        let exe = Path::new(&args[0]);
        let expected = match kind {
            "wm" if wm.is_none() && apps.is_empty() => "win31-framed-wm",
            "app" if wm.is_some() && apps.len() < 32 => "progman-group",
            _ => return Err(err("unexpected session row")),
        };
        if !exe.is_absolute()
            || exe.file_name().and_then(|s| s.to_str()) != Some(expected)
            || exe.canonicalize()? != bin_dir.join(expected)
            || !exe.is_file()
            || exe.metadata()?.permissions().mode() & 0o111 == 0
            || args[1..].iter().any(|a| a == "--display")
        {
            return Err(err(format!(
                "invalid session executable or argument: {}",
                exe.display()
            )));
        }
        match kind {
            "wm" => wm = Some(args),
            _ => apps.push(args),
        }
    }
    if apps.is_empty() {
        return Err(err("expected 1-32 groups in session.tsv"));
    }
    Ok((wm.ok_or_else(|| err("missing window manager"))?, apps))
}

fn program(args: &[String], display: &str) -> Command {
    let mut c = Command::new(&args[0]);
    c.args(&args[1..]).env("DISPLAY", display);
    c
}

struct Owned(Vec<Child>);

impl Drop for Owned {
    fn drop(&mut self) {
        // Only unreaped Children can be signaled: their PIDs remain reserved.
        for child in self.0.iter_mut().rev() {
            if matches!(child.try_wait(), Ok(None)) {
                unsafe { kill(child.id() as i32, TERM) };
            }
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let mut running = false;
            for child in &mut self.0 {
                running |= matches!(child.try_wait(), Ok(None));
            }
            if !running || Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        for child in self.0.iter_mut().rev() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}

fn readable(pipe: &ChildStdout, ms: i32) -> io::Result<bool> {
    let mut fd = PollFd {
        fd: pipe.as_raw_fd(),
        events: 1, // POLLIN; HUP and ERR are also reported
        revents: 0,
    };
    let rc = unsafe { poll(&mut fd, 1, ms) };
    if rc < 0 {
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    Ok(rc > 0)
}

fn readiness(pipe: &mut ChildStdout) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut line = Vec::new();
    while !stopping() && Instant::now() < deadline && line.len() < 4096 {
        if !readable(pipe, 100)? {
            continue;
        }
        let mut byte = [0];
        if pipe.read(&mut byte)? == 0 {
            break;
        }
        if byte[0] == b'\n' {
            let line = String::from_utf8_lossy(&line);
            if line == "NATIVE_X11_HOST_WM_READY" || line.starts_with("NATIVE_X11_HOST_WM_READY ") {
                println!("{line}");
                io::stdout().flush()?;
                return Ok(());
            }
            break;
        }
        line.push(byte[0]);
    }
    if stopping() {
        return Ok(());
    }
    Err(err(
        "X11 host could not claim this display (already managed or readiness failed)",
    ))
}

pub fn run(path: &Path, bin_dir: &Path, display: &str) -> io::Result<()> {
    if !local_display(display) {
        return Err(err("use an explicit local X11 display, e.g. :99"));
    }
    let (wm, apps) = load(path, bin_dir)?;
    STOP.store(false, Ordering::Relaxed);
    unsafe {
        signal(TERM, stop);
        signal(INT, stop);
    }

    let mut children = Owned(vec![]);
    let result = (|| {
        let host = program(&wm, display)
            .args(["--display", display])
            .stdout(Stdio::piped())
            .spawn()?;
        children.0.push(host);
        let mut pipe = children.0[0]
            .stdout
            .take()
            .ok_or_else(|| err("WM readiness pipe missing"))?;
        readiness(&mut pipe)?;
        if stopping() {
            return Ok(());
        }
        // Reuse one Program Manager process and one X11 connection for all
        // independent groups. Each manifest row was validated by load().
        let mut groups = Command::new(&apps[0][0]);
        groups.arg("--session-groups").env("DISPLAY", display);
        for args in &apps {
            groups.arg((args.len() - 1).to_string()).args(&args[1..]);
        }
        children.0.push(groups.spawn()?);
        println!("WIN31_SESSION_STARTED apps={}", apps.len());
        io::stdout().flush()?;
        loop {
            if stopping() {
                return Ok(());
            }
            if let Some(status) = children.0[0].try_wait()? {
                return Err(err(format!("window manager exited: {status}")));
            }
            let mut running = false;
            for child in &mut children.0[1..] {
                match child.try_wait()? {
                    Some(status) if !status.success() => {
                        return Err(err(format!("shell component exited: {status}")));
                    }
                    None => running = true,
                    _ => {}
                }
            }
            if !running {
                return Ok(());
            }
            // Drain remaining WM logs without a thread or unbounded buffer.
            if readable(&pipe, 200)? {
                let mut bytes = [0; 4096];
                let n = pipe.read(&mut bytes)?;
                if n != 0 {
                    io::stdout().write_all(&bytes[..n])?;
                } else {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    })();
    drop(children);
    if stopping() {
        println!("Session stopped");
        Ok(())
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_local_displays() {
        for s in [":0", ":99", ":99.1"] {
            assert!(local_display(s), "{s}");
        }
        for s in ["", "localhost:0", ":.0", ":0.", ":0.1.2", ":x", ":-1"] {
            assert!(!local_display(s), "{s}");
        }
    }
}
