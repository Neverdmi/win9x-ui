//! Runtime parser for legacy dialog resource syntax used by Control Panel.
//! Does not include any original template or captions.
use std::path::Path;
use win31_linux::abi::Defines;
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}
impl Rect {
    pub fn hits(self, x: i16, y: i16) -> bool {
        i32::from(x) >= i32::from(self.x)
            && i32::from(y) >= i32::from(self.y)
            && i32::from(x) < i32::from(self.x + self.w)
            && i32::from(y) < i32::from(self.y + self.h)
    }
    pub fn scale(self) -> Self {
        Self {
            x: self.x * 2,
            y: self.y * 2,
            w: self.w * 2,
            h: self.h * 2,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Group,
    Left,
    Right,
    Scrollbar,
    Edit,
    DefaultButton,
    Button,
}
#[derive(Debug, Clone)]
pub struct Control {
    pub id: Option<u16>,
    pub label: String,
    pub kind: Kind,
    pub rect: Rect,
}
#[derive(Debug, Clone)]
pub struct Dialog {
    pub caption: String,
    pub rect: Rect,
    pub controls: Vec<Control>,
}
fn tokens(line: &str) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    let mut token = String::new();
    let mut in_string = false;
    for ch in line.chars() {
        if ch == '"' {
            token.push(ch);
            in_string = !in_string;
        } else if !in_string && (ch.is_ascii_whitespace() || ch == ',') {
            if !token.is_empty() {
                v.push(std::mem::take(&mut token));
            }
        } else {
            token.push(ch);
        }
    }
    if in_string {
        return Err("unterminated literal".into());
    }
    if !token.is_empty() {
        v.push(token);
    }
    Ok(v)
}
fn unquote(s: &str) -> Result<String, String> {
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map(str::to_owned)
        .ok_or("expected quoted field".into())
}
fn coords(f: &[String]) -> Result<Rect, String> {
    if f.len() != 4 {
        return Err("coordinate count".into());
    }
    let a = f
        .iter()
        .map(|s| s.parse::<u16>().map_err(|_| "bad coordinate"))
        .collect::<Result<Vec<_>, _>>()?;
    if a.iter().any(|&n| n > 1000)
        || a[2] == 0
        || a[3] == 0
        || a[0] + a[2] > 1000
        || a[1] + a[3] > 1000
    {
        return Err("coordinate range".into());
    }
    Ok(Rect {
        x: a[0],
        y: a[1],
        w: a[2],
        h: a[3],
    })
}
pub fn parse(text: &str, defs: &Defines) -> Result<Dialog, String> {
    if text.len() > 1024 * 1024 {
        return Err("resource too large".into());
    }
    let mut active = false;
    let mut body = false;
    let mut comment = false;
    let mut dialog = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("/*") {
            comment = true;
        }
        if comment {
            if line.contains("*/") {
                comment = false;
            }
            continue;
        }
        if line.starts_with("//") || line.is_empty() {
            continue;
        }
        if !active {
            if line.starts_with("DLG_KEYBOARD ") {
                let f = tokens(line)?;
                if f.len() < 6 || f[1] != "DIALOG" {
                    return Err("wrong dialog type".into());
                }
                let rect = coords(&f[f.len() - 4..])?;
                dialog = Some(Dialog {
                    caption: String::new(),
                    rect,
                    controls: Vec::new(),
                });
                active = true;
            }
            continue;
        }
        let d = dialog.as_mut().unwrap();
        if line == "BEGIN" {
            body = true;
            continue;
        }
        if line == "END" && body {
            if d.caption.is_empty() {
                return Err("missing caption".into());
            }
            return Ok(dialog.unwrap());
        }
        let f = tokens(line)?;
        if !body {
            if f[0] == "CAPTION" {
                d.caption = unquote(f.get(1).ok_or("caption missing")?)?;
            }
            continue;
        }
        if f.len() < 7 || d.controls.len() > 128 {
            return Err("invalid control".into());
        }
        let label = unquote(&f[1])?;
        let id = defs.resolve(&f[2]).or_else(|| match f[2].as_str() {
            "IDOK" => Some(1),
            "IDCANCEL" => Some(2),
            _ => None,
        });
        let (kind, where_coords) = match f[0].as_str() {
            "GROUPBOX" => (Kind::Group, 3),
            "LTEXT" => (Kind::Left, 3),
            "RTEXT" => (Kind::Right, 3),
            "PUSHBUTTON" => (Kind::Button, 3),
            "DEFPUSHBUTTON" => (Kind::DefaultButton, 3),
            "CONTROL" if f.len() >= 9 => (
                match unquote(&f[3])?.as_str() {
                    "scrollbar" => Kind::Scrollbar,
                    "edit" => Kind::Edit,
                    _ => return Err("unsupported control class".into()),
                },
                f.len() - 4,
            ),
            _ => return Err(format!("unsupported statement {}", f[0])),
        };
        let rect = coords(
            f.get(where_coords..where_coords + 4)
                .ok_or("missing rectangle")?,
        )?;
        if rect.x + rect.w > d.rect.w || rect.y + rect.h > d.rect.h {
            return Err("control outside dialog".into());
        }
        d.controls.push(Control {
            id,
            label,
            kind,
            rect,
        });
    }
    Err("keyboard dialog missing or incomplete".into())
}
pub fn load(path: &Path, defs: &Defines) -> Result<Dialog, Box<dyn std::error::Error>> {
    let b = std::fs::read(path)?;
    if b.len() > 1024 * 1024 {
        return Err("resource too large".into());
    }
    let s = b.into_iter().map(char::from).collect::<String>();
    Ok(parse(&s, defs)?)
}
