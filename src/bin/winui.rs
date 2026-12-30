use std::{
    env,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

const HELP: &str = "\
winui start     Start a real Xorg session from a local text console.
winui session   Run the desktop on the X display supplied by startx/xinit.
winui prepare   Generate the session manifest from existing native binaries.
winui build     Build the native applications into a new output directory.

Optional environment variables: WINUI_ROOT, WINUI_BUILD_DIR, WINUI_SESSION_DIR.
The defaults use the checkout and its sibling win31-build / win31-session
directories. The first start creates the manifest; subsequent starts reuse it.
";

struct Layout {
    root: PathBuf,
    source: PathBuf,
    build: PathBuf,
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
        let build = output_path("WINUI_BUILD_DIR", parent.join("win31-build"))?;
        let session = output_path("WINUI_SESSION_DIR", parent.join("win31-session"))?;
        let source = root.join("local-original");
        Ok(Self {
            root,
            source,
            build,
            session,
        })
    }

    fn helper(&self, mode: &str, out: &Path) -> Command {
        let mut c = Command::new("python3");
        c.arg(self.root.join("tools/local-desktop.py"))
            .arg(mode)
            .arg(&self.source)
            .arg(out)
            .current_dir(&self.root);
        c
    }

    fn prepare(&self) -> io::Result<()> {
        let manifest = self.session.join("session.json");
        if manifest.is_file() {
            return Ok(());
        }
        if !self.build.join("bin").is_dir() {
            return Err(io::Error::other(
                "native applications not built: run winui build first",
            ));
        }
        if self.session.exists() {
            return Err(io::Error::other(
                "session directory exists without session.json; set WINUI_SESSION_DIR to a fresh path",
            ));
        }
        checked(
            self.helper("session", &self.session)
                .arg(self.build.join("bin"))
                .status()?,
        )
    }

    fn build(&self) -> io::Result<()> {
        if self.build.exists() {
            return Err(io::Error::other(
                "build directory already exists; keep the existing files or set WINUI_BUILD_DIR to a fresh path",
            ));
        }
        checked(self.helper("build", &self.build).status()?)
    }

    fn propagate(&self, c: &mut Command) {
        c.env("WINUI_ROOT", &self.root)
            .env("WINUI_BUILD_DIR", &self.build)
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

#[cfg(unix)]
fn replace(c: &mut Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Keep the real xinit client as the foreground process. No detached
    // wrappers are left to interfere with normal X server shutdown.
    Err(c.exec())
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

fn session_command(layout: &Layout, display: &OsString) -> Command {
    let mut c = Command::new("python3");
    c.arg(layout.root.join("tools/run-session.py"))
        .arg("--display")
        .arg(display)
        .arg("--manifest")
        .arg(layout.session.join("session.json"));
    c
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
    if !matches!(cmd, "start" | "session" | "prepare" | "build") {
        return Err(io::Error::other("unknown command; see winui --help"));
    }
    if cfg!(not(target_os = "linux")) {
        return Err(io::Error::other("winui needs native Linux"));
    }
    let layout = Layout::find()?;
    match cmd {
        "build" => layout.build(),
        "prepare" => layout.prepare(),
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
            let display = env::var_os("DISPLAY")
                .filter(|d| !d.is_empty())
                .ok_or_else(|| io::Error::other("no DISPLAY; use winui start or startx"))?;
            layout.prepare()?;
            replace(&mut session_command(&layout, &display))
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
            session: "/session".into(),
        }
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

    #[test]
    fn session_passes_display_and_manifest_as_separate_arguments() {
        let c = session_command(&layout(), &":42".into());
        assert_eq!(c.get_program(), "python3");
        let expected_script = Path::new("/checkout").join("tools/run-session.py");
        let expected_manifest = Path::new("/session").join("session.json");
        let args = c.get_args().collect::<Vec<_>>();
        assert_eq!(args[0], expected_script.as_os_str());
        assert_eq!(&args[1..4], ["--display", ":42", "--manifest"]);
        assert_eq!(args[4], expected_manifest.as_os_str());
    }
}
