//! Native Rust Character Map grid and RTF encoding. Clipboard remains process-local.
use std::cell::RefCell;
use win31_linux::abi::Defines;
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub edit: u16,
    pub font: u16,
    pub copy: u16,
    pub select: u16,
    pub close: u16,
    pub help: u16,
    pub rtf: u16,
}
impl Ids {
    pub fn read(d: &Defines) -> Option<Self> {
        Some(Self {
            edit: d.resolve("ID_STRING")?,
            font: d.resolve("ID_FONT")?,
            copy: d.resolve("ID_COPY")?,
            select: d.resolve("ID_SELECT")?,
            close: d.resolve("ID_CLOSE")?,
            help: d.resolve("ID_HELP")?,
            rtf: d.resolve("IDS_RTF")?,
        })
    }
}
#[derive(Debug, Clone)]
struct Host {
    edit: Vec<u8>,
    range: (u16, u16),
    font: String,
    allow_open: bool,
    clipboard: (Vec<u8>, Vec<u8>),
}
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn with<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(|h| f(h.as_mut().unwrap()))
}
pub fn shape() -> (i32, i32, i32, i32) {
    (32, 7, 32, 255)
}
pub fn hit(x: i32, y: i32, w: i32, h: i32) -> u8 {
    assert!(x >= 0 && y >= 0 && x <= 32767 && y <= 32767 && w > 0 && h > 0);
    let (cols, rows, first, _) = shape();
    (first + (y / h).min(rows - 1) * cols + (x / w).min(cols - 1)) as u8
}
pub fn init(_ids: Ids, _rtf_name: &str) {
    HOST.with_borrow_mut(|h| {
        *h = Some(Host {
            edit: Vec::new(),
            range: (0, 0),
            font: "fixed".into(),
            allow_open: true,
            clipboard: (Vec::new(), Vec::new()),
        })
    });
}
pub fn font(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 31
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' ')
    {
        return Err("invalid fixture font name".into());
    }
    with(|h| h.font = name.into());
    Ok(())
}
pub fn set_text(v: Vec<u8>, start: u16, end: u16) -> Result<(), String> {
    if v.len() > 256 || v.contains(&0) || start > end || usize::from(end) > v.len() {
        return Err("invalid fixture edit contents/range".into());
    }
    with(|h| {
        h.edit = v;
        h.range = (start, end);
    });
    Ok(())
}
pub fn text() -> Vec<u8> {
    with(|h| h.edit.clone())
}
pub fn append(ch: u8) -> Result<(), String> {
    let mut v = text();
    if v.len() == 256 || ch == 0 {
        return Err("edit buffer limit".into());
    }
    v.push(ch);
    let n = v.len() as u16;
    set_text(v, n, n)
}
pub fn copy() -> Result<(Vec<u8>, Vec<u8>), String> {
    with(|h| {
        if h.allow_open && !h.edit.is_empty() {
            let (start, end) = h.range;
            let selection = if start == end {
                h.edit.as_slice()
            } else {
                &h.edit[usize::from(start)..usize::from(end)]
            };
            let mut rtf = format!(
                "{{\\rtf1\\ansi{{\\fonttbl{{\\f0\\fmodern {};}}}}\\f0 ",
                h.font
            )
            .into_bytes();
            for &b in selection {
                match b {
                    b'{' | b'}' | b'\\' => {
                        rtf.push(b'\\');
                        rtf.push(b);
                    }
                    b'\n' => rtf.extend_from_slice(b"\\line "),
                    b'\t' => rtf.extend_from_slice(b"\\tab "),
                    32..=126 => rtf.push(b),
                    _ => rtf.extend(format!("\\'{b:02x}").bytes()),
                }
            }
            rtf.push(b'}');
            h.clipboard = (selection.to_vec(), rtf);
        }
        Ok(h.clipboard.clone())
    })
}
pub fn proof(ids: Ids, rtf_name: &str) -> Result<(), String> {
    let (cols, rows, first, last) = shape();
    if cols * rows != last - first + 1 || !(1..=64).contains(&cols) || !(1..=16).contains(&rows) {
        return Err("unexpected grid shape".into());
    }
    for row in 0..rows {
        for col in 0..cols {
            if i32::from(hit(col * 18 + 2, row * 23 + 2, 18, 23)) != first + row * cols + col {
                return Err("original hit test mismatch".into());
            }
        }
    }
    if i32::from(hit(32767, 32767, 18, 23)) != last {
        return Err("clamp mismatch".into());
    }
    init(ids, rtf_name);
    set_text(vec![b'A', b'{', b'\\', 0xa3, b'}', b'Z'], 1, 5)?;
    let (plain, rtf) = copy()?;
    if plain != vec![b'{', b'\\', 0xa3, b'}']
        || !rtf.windows(4).any(|s| s == b"\\'a3")
        || !rtf.windows(2).any(|s| s == b"\\{")
        || !rtf.windows(2).any(|s| s == b"\\}")
        || !rtf.windows(2).any(|s| s == b"\\\\")
    {
        return Err(format!("copy/rtf mismatch: {plain:?} {rtf:?}"));
    }
    set_text(b"whole".to_vec(), 0, 0)?;
    let (p, _) = copy()?;
    if p != b"whole" {
        return Err("whole copy mismatch".into());
    }
    set_text(Vec::new(), 0, 0)?;
    if copy()?.0 != b"whole" {
        return Err("empty changed clipboard".into());
    }
    set_text(b"blocked".to_vec(), 0, 0)?;
    with(|h| h.allow_open = false);
    if copy()?.0 != b"whole" {
        return Err("failed-open changed clipboard".into());
    }
    Ok(())
}
