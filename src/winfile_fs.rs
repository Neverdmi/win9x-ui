//! Ordinary-user filesystem operations for the native File Manager.
//! No shell, subprocess, chmod escalation, or automatic execution.
use std::io::{Read, Write};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub type R<T> = Result<T, Box<dyn std::error::Error>>;
const MAX_COPY_NODES: usize = 8192;
const MAX_COPY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
static NEXT: AtomicU64 = AtomicU64::new(0);

pub fn home() -> R<PathBuf> {
    let p = std::env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .ok_or("HOME is not set")?;
    directory(Path::new(&p))
}

pub fn directory(path: &Path) -> R<PathBuf> {
    let p = path.canonicalize()?;
    if !p.is_dir() {
        return Err("not a directory".into());
    }
    // Verify directory read access now, rather than changing the current view
    // before discovering EACCES.
    fs::read_dir(&p)?;
    Ok(p)
}

pub fn input_path(base: &Path, value: &str) -> R<PathBuf> {
    if value.is_empty() || value.contains('\0') {
        return Err("enter a path".into());
    }
    if value == "~" {
        return home();
    }
    if let Some(s) = value.strip_prefix("~/") {
        return Ok(home()?.join(s));
    }
    let p = Path::new(value);
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    })
}

/// Old generated Program Manager groups passed <session>/files positionally.
/// Only the exact generated scratch-directory shape is recognized. New explicit
/// --directory arguments always take precedence.
pub fn legacy_scratch(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n == "files")
        && p.parent().is_some_and(|d| {
            d.join("Main.grp").is_file()
                && d.join("Main.launch.tsv").is_file()
                && (d.join("session.tsv").is_file() || d.join("session.json").is_file())
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    File,
    Directory,
    Link,
    Other,
}
fn kind(m: &fs::Metadata) -> Kind {
    let t = m.file_type();
    if t.is_symlink() {
        Kind::Link
    } else if t.is_dir() {
        Kind::Directory
    } else if t.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    kind: Kind,
    len: u64,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    mode: u32,
    #[cfg(unix)]
    mtime: (i64, i64),
    #[cfg(unix)]
    ctime: (i64, i64),
    #[cfg(not(unix))]
    modified: Option<std::time::SystemTime>,
}
impl Identity {
    fn from(m: &fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            kind: kind(m),
            len: m.len(),
            #[cfg(unix)]
            dev: m.dev(),
            #[cfg(unix)]
            ino: m.ino(),
            #[cfg(unix)]
            mode: m.mode(),
            #[cfg(unix)]
            mtime: (m.mtime(), m.mtime_nsec()),
            #[cfg(unix)]
            ctime: (m.ctime(), m.ctime_nsec()),
            #[cfg(not(unix))]
            modified: m.modified().ok(),
        }
    }
    fn read(p: &Path) -> R<Self> {
        Ok(Self::from(&fs::symlink_metadata(p)?))
    }
    fn check(&self, p: &Path) -> R<()> {
        if &Self::read(p)? != self {
            return Err("file changed since selection; select it again".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Object {
    pub path: PathBuf,
    id: Identity,
}
impl Object {
    pub fn capture(path: PathBuf) -> R<Self> {
        let id = Identity::read(&path)?;
        if id.kind == Kind::Other {
            return Err("special device or pipe is not supported".into());
        }
        Ok(Self { path, id })
    }
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Copy,
    Move,
    Rename,
    Delete,
}
#[derive(Debug)]
pub struct Plan {
    operation: Operation,
    source: Object,
    destination: Option<PathBuf>,
    overwrite: Option<Identity>,
}

fn canonical_parent(path: &Path) -> R<PathBuf> {
    let name = path.file_name().ok_or("a destination name is required")?;
    if path.parent().is_none() {
        return Err("destination parent is missing".into());
    }
    let parent = directory(path.parent().unwrap())?;
    Ok(parent.join(name))
}

pub fn mkdir(base: &Path, value: &str) -> R<PathBuf> {
    let to = canonical_parent(&input_path(base, value)?)?;
    fs::create_dir(&to)?;
    Ok(to)
}

impl Plan {
    pub fn delete(source: Object) -> Self {
        Self {
            operation: Operation::Delete,
            source,
            destination: None,
            overwrite: None,
        }
    }
    pub fn destination(operation: Operation, source: Object, base: &Path, value: &str) -> R<Self> {
        let to = if operation == Operation::Rename {
            let name = Path::new(value);
            if value.is_empty()
                || name.file_name() != Some(name.as_os_str())
                || value == "."
                || value == ".."
                || value.contains('\0')
            {
                return Err("Rename requires a single new name".into());
            }
            source
                .path
                .parent()
                .ok_or("source parent missing")?
                .join(name)
        } else {
            let p = input_path(base, value)?;
            // Existing directory is a destination folder (not replaced).
            if p.is_dir() {
                p.join(source.path.file_name().ok_or("source name missing")?)
            } else {
                p
            }
        };
        let to = canonical_parent(&to)?;
        if to == source.path {
            return Err("source and destination are the same".into());
        }
        if source.id.kind == Kind::Directory && to.starts_with(&source.path) {
            return Err("a directory cannot be copied or moved into itself".into());
        }
        let overwrite = match fs::symlink_metadata(&to) {
            Ok(m) => {
                let id = Identity::from(&m);
                if source.id.kind != Kind::File || id.kind != Kind::File {
                    return Err(
                        "only existing regular files may be replaced; choose a new name".into(),
                    );
                }
                #[cfg(unix)]
                if id.dev == source.id.dev && id.ino == source.id.ino {
                    return Err("source and destination refer to the same file".into());
                }
                Some(id)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            operation,
            source,
            destination: Some(to),
            overwrite,
        })
    }
    pub fn needs_confirmation(&self) -> bool {
        self.operation == Operation::Delete || self.overwrite.is_some()
    }
    pub fn summary(&self) -> String {
        match (&self.operation, &self.destination) {
            (Operation::Delete, _) => format!(
                "Permanently delete {}? (Directories must be empty.)",
                self.source.path.display()
            ),
            (_, Some(to)) => format!("Replace existing file {}?", to.display()),
            _ => String::new(),
        }
    }
    pub fn execute(self, confirmed: bool) -> R<String> {
        if self.needs_confirmation() && !confirmed {
            return Err("confirmation required".into());
        }
        self.source.id.check(&self.source.path)?;
        if self.operation == Operation::Delete {
            if self.source.id.kind == Kind::Directory {
                fs::remove_dir(&self.source.path)?;
            } else {
                fs::remove_file(&self.source.path)?;
            }
            return Ok(format!("Deleted {}", self.source.path.display()));
        }
        let to = self.destination.as_ref().unwrap();
        if let Some(id) = &self.overwrite {
            id.check(to)?;
        } else if fs::symlink_metadata(to).is_ok() {
            return Err("destination appeared; choose another destination".into());
        }
        if self.operation == Operation::Copy {
            copy_commit(&self.source, to, self.overwrite.as_ref())?;
        } else if self.overwrite.is_some() {
            // Explicitly confirmed regular-file replacement; identity checked
            // immediately above, and rename does not follow symlinks.
            fs::rename(&self.source.path, to)?;
        } else {
            let result = rename_new(&self.source.path, to);
            if let Err(e) = result {
                // Cross-filesystem file move: publish a complete independent
                // copy, then remove the exact original only if still unchanged.
                if e.raw_os_error() == Some(18) && self.source.id.kind != Kind::Directory {
                    copy_commit(&self.source, to, None)?;
                    self.source.id.check(&self.source.path)?;
                    fs::remove_file(&self.source.path)?;
                } else {
                    return Err(e.into());
                }
            }
        }
        Ok(format!("{:?}: {}", self.operation, to.display()))
    }
}

fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    // Linux renameat2(RENAME_NOREPLACE) prevents an unconfirmed overwrite
    // even if the destination was created after the UI checked it.
    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "x86",
            target_arch = "arm",
            target_arch = "riscv64"
        )
    ))]
    {
        use std::ffi::{c_long, CString};
        use std::os::unix::ffi::OsStrExt;
        extern "C" {
            fn syscall(n: c_long, ...) -> c_long;
        }
        #[cfg(target_arch = "x86_64")]
        const SYS: c_long = 316;
        #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
        const SYS: c_long = 276;
        #[cfg(target_arch = "x86")]
        const SYS: c_long = 353;
        #[cfg(target_arch = "arm")]
        const SYS: c_long = 382;
        let a = CString::new(from.as_os_str().as_bytes())?;
        let b = CString::new(to.as_os_str().as_bytes())?;
        let rc = unsafe { syscall(SYS, -100i32, a.as_ptr(), -100i32, b.as_ptr(), 1u32) };
        if rc == 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if !matches!(e.raw_os_error(), Some(38 | 22 | 95)) {
            return Err(e);
        }
    }
    // WSL1 and older Linux kernels lack renameat2. Reserve a new directory
    // using exclusive mkdir, then replace only our own verified empty
    // reservation. This never replaces a pre-existing directory; it is not
    // a security boundary against another process racing to rename our
    // reservation in the same writable parent between the final check and
    // rename. For files the link fallback remains atomically no-replace.
    if fs::symlink_metadata(from)?.is_dir() {
        fs::create_dir(to)?;
        let reserved = fs::symlink_metadata(to).map(|m| Identity::from(&m))?;
        let result = (|| -> io::Result<()> {
            if Identity::from(&fs::symlink_metadata(to)?) != reserved {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "destination reservation changed",
                ));
            }
            fs::rename(from, to)
        })();
        if result.is_err() && fs::symlink_metadata(to).is_ok_and(|m| Identity::from(&m) == reserved)
        {
            let _ = fs::remove_dir(to);
        }
        return result;
    }
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

struct Budget {
    nodes: usize,
    bytes: u64,
}
fn copy_tree(from: &Path, to: &Path, depth: usize, b: &mut Budget) -> R<()> {
    b.nodes += 1;
    if depth > 64 || b.nodes > MAX_COPY_NODES {
        return Err("copy exceeds directory safety limit".into());
    }
    let m = fs::symlink_metadata(from)?;
    match kind(&m) {
        Kind::File => {
            b.bytes = b.bytes.checked_add(m.len()).ok_or("copy size overflow")?;
            if b.bytes > MAX_COPY_BYTES {
                return Err("copy exceeds 4 GiB safety limit".into());
            }
            let mut opts = fs::OpenOptions::new();
            opts.read(true);
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.custom_flags(0x20000 | 0x800); // O_NOFOLLOW | O_NONBLOCK
            }
            let mut input = opts.open(from)?;
            let id = Identity::from(&m);
            if Identity::from(&input.metadata()?) != id {
                return Err("copy source changed".into());
            }
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(to)?;
            let copied = io::copy(
                &mut Read::by_ref(&mut input).take(m.len().saturating_add(1)),
                &mut output,
            )?;
            if copied != m.len() {
                return Err("copy source size changed".into());
            }
            output.flush()?;
            id.check(from)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                output
                    .set_permissions(fs::Permissions::from_mode(m.permissions().mode() & 0o777))?;
            }
        }
        Kind::Directory => {
            fs::create_dir(to)?;
            for e in fs::read_dir(from)? {
                let e = e?;
                copy_tree(&e.path(), &to.join(e.file_name()), depth + 1, b)?;
            }
            Identity::from(&m).check(from)?;
        }
        Kind::Link => {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
            }
            #[cfg(not(unix))]
            {
                return Err("symlink copy is Linux-only".into());
            }
        }
        Kind::Other => return Err("copy of special devices and pipes is not supported".into()),
    }
    Ok(())
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        // The enclosing stage directory was generated by this process and is
        // never supplied by the user. The standard implementation does not
        // follow symlinks during recursive cleanup.
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn stage(parent: &Path) -> R<Stage> {
    for _ in 0..128 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let p = parent.join(format!(".winfile-stage-{}-{n}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&p) {
            Ok(()) => return Ok(Stage(p)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err("could not create private copy stage".into())
}
fn copy_commit(source: &Object, to: &Path, overwrite: Option<&Identity>) -> R<()> {
    let stage = stage(to.parent().ok_or("destination parent missing")?)?;
    let payload = stage.0.join("payload");
    copy_tree(
        &source.path,
        &payload,
        0,
        &mut Budget { nodes: 0, bytes: 0 },
    )?;
    source.id.check(&source.path)?;
    if let Some(id) = overwrite {
        id.check(to)?;
        fs::rename(&payload, to)?;
    } else {
        rename_new(&payload, to)?;
    }
    Ok(())
}

/// Show only bounded text or metadata, never execute or invoke a shell/opener.
pub fn preview(path: &Path) -> R<Vec<String>> {
    let p = path.canonicalize()?;
    let m = fs::symlink_metadata(&p)?;
    if !m.is_file() {
        return Err("not a regular file".into());
    }
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x20000 | 0x800); // nofollow, nonblocking
    }
    let f = opts.open(&p)?;
    if !f.metadata()?.is_file() {
        return Err("file changed during open".into());
    }
    let mut bytes = Vec::new();
    f.take(65_537).read_to_end(&mut bytes)?;
    let mut lines = vec![
        format!("{} bytes | Read-only preview", m.len()),
        String::new(),
    ];
    let truncated = bytes.len() > 65_536;
    bytes.truncate(65_536);
    if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
        lines.push("Binary or non-UTF-8 file. Not executed.".into());
    } else {
        lines.extend(
            String::from_utf8_lossy(&bytes)
                .split('\n')
                .take(2048)
                .map(|s| {
                    s.trim_end_matches('\r')
                        .chars()
                        .map(|c| if c.is_control() { ' ' } else { c })
                        .collect()
                }),
        );
    }
    if truncated {
        lines.push("[Preview limited to first 64 KiB]".into());
    }
    Ok(lines)
}
