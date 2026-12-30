use std::{
    env, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

const HELP: &str = "\
winui start     Start a real Xorg session from a local text console.
winui session   Run the desktop on the X display supplied by startx/xinit.

Optional environment variables: WINUI_ROOT, WINUI_BIN_DIR, WINUI_SESSION_DIR.
The launcher uses target/release from cargo build, with a fallback to the
older sibling win31-build/bin. The first start creates its session manifest.
";

struct Layout {
    root: PathBuf,
    source: PathBuf,
    build: PathBuf,
    bin_dir: PathBuf,
    session: PathBuf,
}

fn is_repo(p: &Path) -> bool {
    p.join("tools/local-desktop.py").is_file() && p.join("Cargo.toml").is_file()
}

fn absolute(p: PathBuf) -> io::Result<PathBuf> {
    if p.is_absolute() {
        Ok(p)
    } else {
        Ok(env::current_dir()?.join(p))
    }
}

fn output_path(name: &str, fallback: PathBuf) -> io::Result<PathBuf> {
    absolute(env::var_os(name).map(PathBuf::from).unwrap_or(fallback))
}

fn complete_desktop(dir: &Path) -> bool {
    [
        "win31-framed-wm",
        "progman-group",
        "chooser-native",
        "winfile-native",
        "taskman-native",
        "control-panel",
        "control-keyboard",
        "accessory-clock",
        "accessory-notepad",
        "printman-native",
        "clipboard-native",
        "accessory-calc",
        "packager-native",
        "sysedit-native",
        "charmap-native",
        "winmine-native",
        "accessory-calendar",
        "accessory-cardfile",
        "terminal-native",
        "pbrush-native",
        "write-native",
        "recorder-native",
        "solitaire-native",
        "tutor-native",
        "wallpaper-native",
    ]
    .iter()
    .all(|name| dir.join(name).is_file())
}

impl Layout {
    fn find() -> io::Result<Self> {
        let root = if let Some(root) = env::var_os("WINUI_ROOT") {
            PathBuf::from(root)
        } else if is_repo(Path::new(env!("CARGO_MANIFEST_DIR"))) {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        } else {
            env::current_dir()?
                .ancestors()
                .find(|p| is_repo(p))
                .map(Path::to_path_buf)
                .ok_or_else(|| io::Error::other("checkout not found; set WINUI_ROOT"))?
        };
        let root = root.canonicalize()?;
        if !is_repo(&root) {
            return Err(io::Error::other("WINUI_ROOT is not a winui checkout"));
        }
        let parent = root
            .parent()
            .ok_or_else(|| io::Error::other("checkout has no parent directory"))?;
        let legacy_override = env::var_os("WINUI_BUILD_DIR").is_some();
        let build = output_path("WINUI_BUILD_DIR", parent.join("win31-build"))?;
        let legacy_bin = build.join("bin");
        let release = root.join("target/release");
        let bin_dir = if let Some(explicit) = env::var_os("WINUI_BIN_DIR") {
            absolute(PathBuf::from(explicit))?
        } else if legacy_override {
            legacy_bin.clone()
        } else if let Some(current) = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|p| complete_desktop(p))
        {
            current
        } else if complete_desktop(&release) || !complete_desktop(&legacy_bin) {
            release
        } else {
            legacy_bin.clone()
        };
        let session_name = if bin_dir == legacy_bin {
            "win31-session"
        } else {
            "win31-session-cargo"
        };
        let session = output_path("WINUI_SESSION_DIR", parent.join(session_name))?;
        let source = root.join("local-original");
        Ok(Self {
            root,
            source,
            build,
            bin_dir,
            session,
        })
    }

    fn prepare(&self) -> io::Result<()> {
        let manifest = self.session.join("session.json");
        let tsv = self.session.join("session.tsv");
        if tsv.is_file() {
            return Ok(());
        }
        let migrate = manifest.is_file();
        if !complete_desktop(&self.bin_dir) {
            return Err(io::Error::other(
                "native applications not built: run cargo build --locked --release first",
            ));
        }
        if self.session.exists() && !migrate {
            return Err(io::Error::other(
                "session directory exists without session.json; set WINUI_SESSION_DIR to a fresh path",
            ));
        }
        let mut c = Command::new("python3");
        c.arg(self.root.join("tools/local-desktop.py"))
            .arg("session")
            .arg(&self.source)
            .arg(&self.session)
            .current_dir(&self.root)
            .arg(&self.bin_dir);
        if migrate {
            c.arg("--export-existing");
        }
        checked(c.status().map_err(|e| command_error("python3", e))?)
    }

    fn propagate(&self, c: &mut Command) {
        c.env("WINUI_ROOT", &self.root)
            .env("WINUI_BUILD_DIR", &self.build)
            .env("WINUI_BIN_DIR", &self.bin_dir)
            .env("WINUI_SESSION_DIR", &self.session);
    }
}

fn checked(s: ExitStatus) -> io::Result<()> {
    if s.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("command failed: {s}")))
    }
}

fn command_error(program: &str, error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::NotFound {
        let hint = match program {
            "startx" => " (install xorg and xinit)",
            "python3" => " (install python3)",
            _ => "",
        };
        io::Error::new(
            error.kind(),
            format!("cannot execute {program}{hint}: {error}"),
        )
    } else {
        io::Error::new(error.kind(), format!("cannot execute {program}: {error}"))
    }
}

#[cfg(unix)]
fn replace(c: &mut Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Keep the real xinit client as the foreground process. No detached
    // wrappers are left to interfere with normal X server shutdown.
    let program = c.get_program().to_string_lossy().into_owned();
    Err(command_error(&program, c.exec()))
}

#[cfg(not(unix))]
fn replace(_: &mut Command) -> io::Result<()> {
    Err(io::Error::other("winui needs a Linux X11 environment"))
}

fn start_command(layout: &Layout, exe: &Path) -> Command {
    let mut c = Command::new("startx");
    c.arg(exe).args(["session", "--", "-nolisten", "tcp"]);
    layout.propagate(&mut c);
    c
}

#[cfg(target_os = "linux")]
#[path = "winui_session/mod.rs"]
mod supervisor;

/// Build an explicit, local launch table for the WM shortcuts. The map
/// never reads executable commands from legacy Program Manager resources.
#[cfg(target_os = "linux")]
fn shortcuts(layout: &Layout) -> io::Result<String> {
    let terminal = layout.bin_dir.join("terminal-native");
    let settings = layout.bin_dir.join("control-panel");
    let rc = layout.source.join("apps/terminal/messages/usa/DYNACOMM.RC");
    let files = layout.bin_dir.join("winfile-native");
    let file_resources = layout.source.join("core/shell/winfile");
    let tasks = layout.bin_dir.join("taskman-native");
    let task_header = layout.source.join("core/shell/taskman/TASKMAN.H");
    let task_rc = layout
        .source
        .join("core/shell/taskman/messages/usa/TASKMAN.RC");
    let field = |p: &Path| -> io::Result<String> {
        let value = p
            .to_str()
            .ok_or_else(|| io::Error::other("shortcut path must be UTF-8"))?;
        if value.contains(['\t', '\n', '\r']) || !p.is_absolute() {
            return Err(io::Error::other("invalid shortcut path"));
        }
        Ok(value.to_owned())
    };
    Ok(format!(
        "terminal\t{}\t{}\nsettings\t{}\t--settings\nfiles\t{}\t{}\ntasks\t{}\t{}\t{}\n",
        field(&terminal)?,
        field(&rc)?,
        field(&settings)?,
        field(&files)?,
        field(&file_resources)?,
        field(&tasks)?,
        field(&task_header)?,
        field(&task_rc)?
    ))
}

#[cfg(target_os = "linux")]
fn publish_shortcuts(layout: &Layout) -> io::Result<()> {
    use std::{fs, io::Write};
    let path = layout.session.join("shortcuts.tsv");
    let tmp = layout
        .session
        .join(format!(".shortcuts-{}.tmp", std::process::id()));
    // Exclusive creation ensures that no unrelated temporary file is replaced.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(shortcuts(layout)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    // No threads have been started here. The supervisor's children inherit
    // this explicit table; the setting is not persisted to the user's shell.
    env::set_var("WINUI_LAUNCH_MAP", path);
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_session(layout: &Layout, display: &str) -> io::Result<()> {
    publish_shortcuts(layout)?;
    supervisor::run(
        &layout.session.join("session.tsv"),
        &layout.bin_dir,
        display,
    )
}

#[cfg(not(target_os = "linux"))]
fn run_session(_: &Layout, _: &str) -> io::Result<()> {
    Err(io::Error::other("winui needs native Linux"))
}

fn run() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return Ok(());
    }
    if args.len() != 1 {
        return Err(io::Error::other("expected one command; see winui --help"));
    }
    let cmd = args[0].to_str().unwrap_or("");
    if !matches!(cmd, "start" | "session") {
        return Err(io::Error::other("unknown command; see winui --help"));
    }
    if cfg!(not(target_os = "linux")) {
        return Err(io::Error::other("winui needs native Linux"));
    }
    let layout = Layout::find()?;
    match cmd {
        "start" => {
            if env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
                return Err(io::Error::other(
                    "an X display is already set; use a local text console to start a new Xorg session",
                ));
            }
            layout.prepare()?;
            let exe = env::current_exe()?;
            replace(&mut start_command(&layout, &exe))
        }
        "session" => {
            let display = env::var("DISPLAY")
                .ok()
                .filter(|d| !d.is_empty())
                .ok_or_else(|| io::Error::other("no DISPLAY; use winui start or startx"))?;
            layout.prepare()?;
            run_session(&layout, &display)
        }
        _ => unreachable!(),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("winui: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            root: "/checkout".into(),
            source: "/checkout/local-original".into(),
            build: "/build".into(),
            bin_dir: "/build/bin".into(),
            session: "/session".into(),
        }
    }

    #[test]
    fn names_missing_runtime_program() {
        let e = command_error("startx", io::Error::from(io::ErrorKind::NotFound));
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert!(e.to_string().contains("startx (install xorg and xinit)"));
        let e = command_error("python3", io::Error::from(io::ErrorKind::NotFound));
        assert!(e.to_string().contains("python3 (install python3)"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn shortcut_launch_map_uses_only_explicit_native_argv() {
        let l = layout();
        let map = shortcuts(&l).unwrap();
        assert!(
            map.contains("terminal\t/build/bin/terminal-native")
                || map.contains("terminal\t/bin/terminal-native")
        );
        assert!(map.contains("apps/terminal/messages/usa/DYNACOMM.RC"));
        assert!(map.contains("\t--settings\n"));
        assert!(map.contains("core/shell/winfile\n"));
        assert!(map.ends_with("core/shell/taskman/messages/usa/TASKMAN.RC\n"));
    }
    #[test]
    fn startx_uses_explicit_absolute_client_and_disables_tcp() {
        let l = layout();
        let c = start_command(&l, Path::new("/usr/local/bin/winui"));
        assert_eq!(c.get_program(), "startx");
        assert_eq!(
            c.get_args().collect::<Vec<_>>(),
            ["/usr/local/bin/winui", "session", "--", "-nolisten", "tcp"],
        );
        assert!(c
            .get_envs()
            .any(|(k, v)| k == "WINUI_ROOT" && v == Some(Path::new("/checkout").as_os_str())));
    }
}
