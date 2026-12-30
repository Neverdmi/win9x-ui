//! Local Linux PTY. The shell is a normal child process of the terminal.
//! No system-wide changes, remote transport, or command interpretation here.
#[cfg(not(target_os = "linux"))]
use std::io;

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::{CStr, OsStr},
        fs::{File, OpenOptions},
        io::{self, Read, Write},
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::{ffi::OsStrExt, fs::OpenOptionsExt, process::CommandExt},
        },
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    // Linux x86-64 constants. No external Rust dependency is needed.
    const O_RDWR: i32 = 2;
    const O_NOCTTY: i32 = 0x100;
    const O_NONBLOCK: i32 = 0x800;
    const O_CLOEXEC: i32 = 0x80000;
    const TIOCSCTTY: usize = 0x540e;
    const TIOCSWINSZ: usize = 0x5414;
    const TIOCGWINSZ: usize = 0x5413;
    #[repr(C)]
    struct Winsize {
        row: u16,
        col: u16,
        xp: u16,
        yp: u16,
    }
    extern "C" {
        fn posix_openpt(flags: i32) -> i32;
        fn grantpt(fd: i32) -> i32;
        fn unlockpt(fd: i32) -> i32;
        fn ptsname_r(fd: i32, buffer: *mut i8, len: usize) -> i32;
        fn ioctl(fd: i32, request: usize, ...) -> i32;
        fn setsid() -> i32;
    }
    fn ok(result: i32) -> io::Result<()> {
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub struct Shell {
        master: Option<File>,
        child: Child,
        pending: Vec<u8>,
        eof: bool,
    }
    impl Shell {
        pub fn start() -> io::Result<Self> {
            let fd = unsafe { posix_openpt(O_RDWR | O_NOCTTY | O_NONBLOCK | O_CLOEXEC) };
            ok(fd)?;
            let master = unsafe { File::from_raw_fd(fd) };
            ok(unsafe { grantpt(fd) })?;
            ok(unsafe { unlockpt(fd) })?;
            let mut name = [0i8; 256];
            let rc = unsafe { ptsname_r(fd, name.as_mut_ptr(), name.len()) };
            if rc != 0 {
                return Err(io::Error::from_raw_os_error(rc));
            }
            let slave = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(O_NOCTTY)
                .open(OsStr::from_bytes(
                    unsafe { CStr::from_ptr(name.as_ptr()) }.to_bytes(),
                ))?;
            let (rows, cols) = super::super::host::dimensions();
            let size = Winsize {
                row: rows as u16,
                col: cols as u16,
                xp: 0,
                yp: 0,
            };
            ok(unsafe { ioctl(slave.as_raw_fd(), TIOCSWINSZ, &size as *const Winsize) })?;
            let mut cmd = Command::new("/bin/bash");
            cmd.arg("-i")
                .env("TERM", "vt100")
                .env_remove("COLORTERM")
                .stdin(Stdio::from(slave.try_clone()?))
                .stdout(Stdio::from(slave.try_clone()?))
                .stderr(Stdio::from(slave));
            // Stdio has already been set up before pre_exec. Acquire the
            // slave as the controlling tty, so Ctrl-C and job control work.
            unsafe {
                cmd.pre_exec(|| {
                    ok(setsid())?;
                    ok(ioctl(0, TIOCSCTTY, 0i32))?;
                    Ok(())
                });
            }
            let child = cmd.spawn()?;
            Ok(Self {
                master: Some(master),
                child,
                pending: Vec::new(),
                eof: false,
            })
        }
        pub fn resize(&self, rows: usize, cols: usize, width: u16, height: u16) -> io::Result<()> {
            let size = Winsize {
                row: rows as u16,
                col: cols as u16,
                xp: width,
                yp: height,
            };
            if self.eof {
                return Ok(());
            }
            let master = self.master.as_ref().expect("master");
            ok(unsafe { ioctl(master.as_raw_fd(), TIOCSWINSZ, &size as *const Winsize) })?;
            let mut observed = Winsize {
                row: 0,
                col: 0,
                xp: 0,
                yp: 0,
            };
            ok(unsafe {
                ioctl(
                    master.as_raw_fd(),
                    TIOCGWINSZ,
                    &mut observed as *mut Winsize,
                )
            })?;
            if (observed.row, observed.col) != (size.row, size.col) {
                return Err(io::Error::other("PTY window size readback mismatch"));
            }
            Ok(())
        }
        pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            if self.eof {
                return Ok(());
            }
            if self.pending.len() + bytes.len() > 65536 {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "terminal input queue full",
                ));
            }
            self.pending.extend_from_slice(bytes);
            self.flush()?;
            Ok(())
        }
        fn flush(&mut self) -> io::Result<()> {
            if self.pending.is_empty() || self.eof {
                return Ok(());
            }
            let master = self.master.as_mut().expect("master");
            match master.write(&self.pending) {
                Ok(n) => {
                    self.pending.drain(..n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) if e.raw_os_error() == Some(5) => self.eof = true,
                Err(e) => return Err(e),
            }
            Ok(())
        }
        /// Pump bounded chunks, leaving time for the X11 event loop.
        pub fn pump(&mut self, output: &mut super::Output) -> io::Result<(bool, bool)> {
            self.flush()?;
            let mut changed = false;
            if !self.eof {
                let mut buf = [0u8; 4096];
                for _ in 0..16 {
                    match self.master.as_mut().expect("master").read(&mut buf) {
                        Ok(0) => {
                            self.eof = true;
                            break;
                        }
                        Ok(n) => {
                            output.feed(&buf[..n]);
                            changed = true;
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) if e.raw_os_error() == Some(5) => {
                            self.eof = true;
                            break;
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            let exited = self.child.try_wait()?.is_some();
            // Close when the shell exits even if a background job still holds the slave.
            Ok((changed, exited))
        }
    }
    impl Drop for Shell {
        fn drop(&mut self) {
            // Closing the master hangs up this PTY, not any other terminal.
            drop(self.master.take());
            let deadline = Instant::now() + Duration::from_millis(250);
            loop {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    return;
                }
                if Instant::now() >= deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::Shell;

#[cfg(not(target_os = "linux"))]
pub struct Shell;
#[cfg(not(target_os = "linux"))]
impl Shell {
    pub fn start() -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Linux PTY required",
        ))
    }
    pub fn resize(&self, _: usize, _: usize, _: u16, _: u16) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Linux PTY required",
        ))
    }
    pub fn send(&mut self, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
    pub fn pump(&mut self, _: &mut Output) -> io::Result<(bool, bool)> {
        Ok((false, true))
    }
}

// Shell programs may emit arbitrary bytes. Present only the supported ANSI
// subset to the bounded Rust terminal parser; ignore unsupported private
// modes and string controls in their entirety, never treat them as input.
#[derive(Default)]
#[cfg(target_os = "linux")]
enum State {
    #[default]
    Text,
    Escape,
    EscapeIntermediate,
    Csi(Vec<u8>),
    String,
    StringEscape,
    CsiDiscard,
}
#[derive(Default)]
pub struct Output {
    #[cfg(target_os = "linux")]
    state: State,
}
#[cfg(target_os = "linux")]
impl Output {
    pub fn feed(&mut self, bytes: &[u8]) {
        use State::*;
        for &b in bytes {
            let prev = std::mem::take(&mut self.state);
            self.state = match prev {
                Text => match b {
                    27 => Escape,
                    8 | 9 | 10 | 12 | 13 | 32..=126 => {
                        super::host::feed(&[b]);
                        Text
                    }
                    _ => Text,
                },
                Escape => match b {
                    b'[' => Csi(Vec::new()),
                    b']' | b'P' | b'^' | b'_' | b'X' => String,
                    0x20..=0x2f => EscapeIntermediate,
                    b'7' | b'8' | b'H' => {
                        super::host::feed(&[27, b]);
                        Text
                    }
                    b'D' => {
                        super::host::feed(b"\n");
                        Text
                    }
                    b'E' => {
                        super::host::feed(b"\r\n");
                        Text
                    }
                    27 => Escape,
                    _ => Text,
                },
                EscapeIntermediate => {
                    if b == 27 {
                        Escape
                    } else if (0x30..=0x7e).contains(&b) {
                        Text
                    } else {
                        EscapeIntermediate
                    }
                }
                Csi(mut seq) => {
                    if b == 27 {
                        Escape
                    } else if (0x40..=0x7e).contains(&b) {
                        // The terminal parser supports bounded numeric CSI.
                        let good = seq.iter().all(|b| b.is_ascii_digit() || *b == b';')
                            && seq.split(|b| *b == b';').all(|n| n.len() <= 3)
                            && seq.iter().filter(|b| **b == b';').count() <= 8;
                        if good && b"HfABCDJKmg".contains(&b) {
                            let mut s = vec![27, b'['];
                            s.extend(seq);
                            s.push(b);
                            super::host::feed(&s);
                        }
                        Text
                    } else if (0x20..=0x3f).contains(&b) && seq.len() < 40 {
                        seq.push(b);
                        Csi(seq)
                    } else {
                        CsiDiscard
                    }
                }
                CsiDiscard => {
                    if b == 27 {
                        Escape
                    } else if (0x40..=0x7e).contains(&b) {
                        Text
                    } else {
                        CsiDiscard
                    }
                }
                String => match b {
                    7 => Text,
                    27 => StringEscape,
                    _ => String,
                },
                StringEscape => match b {
                    b'\\' | 7 => Text,
                    27 => StringEscape,
                    _ => String,
                },
            }
        }
    }
}
