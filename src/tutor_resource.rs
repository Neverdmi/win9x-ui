//! External tutorial dialog and reference topic reader.
use std::{collections::BTreeMap, path::Path};
use win31_linux::{abi::Defines, model::Rect};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Debug)]
pub struct Control {
    pub kind: String,
    pub id: u16,
    pub label: String,
    pub rect: Rect,
}
#[derive(Clone, Debug)]
pub struct Dialog {
    pub width: u16,
    pub height: u16,
    pub controls: Vec<Control>,
}
fn text(p: &Path) -> Result<String> {
    let b = std::fs::read(p)?;
    if b.len() > 1024 * 1024 {
        return Err("resource limit".into());
    }
    Ok(b.into_iter().map(char::from).collect())
}
fn toks(l: &str) -> Result<Vec<String>> {
    let mut v = vec![];
    let mut tok = String::new();
    let mut q = false;
    for c in l.chars() {
        if c == '"' {
            tok.push(c);
            q = !q;
        } else if !q && (c == ',' || c.is_whitespace()) {
            if !tok.is_empty() {
                v.push(std::mem::take(&mut tok));
            }
        } else {
            tok.push(c);
        }
    }
    if q {
        return Err("unterminated string".into());
    }
    if !tok.is_empty() {
        v.push(tok);
    }
    Ok(v)
}
fn unquote(s: &str) -> Result<String> {
    Ok(s.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .ok_or("missing label")?
        .into())
}
fn rect(v: &[String]) -> Result<Rect> {
    let v = v
        .iter()
        .map(|n| n.parse::<u16>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if v.len() != 4 || v.iter().any(|&n| n > 1000) || v[2] == 0 || v[3] == 0 {
        return Err("invalid rectangle".into());
    }
    Ok(Rect {
        x: (v[0] * 2) as i16,
        y: (v[1] * 2) as i16,
        w: v[2] * 2,
        h: v[3] * 2,
    })
}
fn parse_control(l: &str, defs: &Defines) -> Result<Control> {
    let t = toks(l)?;
    if t.len() < 7 {
        return Err(format!("control malformed {l}").into());
    }
    let r = if t[0] == "CONTROL" {
        rect(t.get(t.len() - 4..).ok_or("missing rect")?)?
    } else {
        rect(t.get(3..7).ok_or("missing rect")?)?
    };
    let id = defs
        .resolve(&t[2])
        .or_else(|| match t[2].as_str() {
            "IDOK" => Some(1),
            "IDCANCEL" => Some(2),
            _ => None,
        })
        .ok_or("missing resource identifier")?;
    Ok(Control {
        kind: if t[0] == "CONTROL" {
            unquote(&t[3])?
        } else {
            t[0].clone()
        },
        id,
        label: unquote(&t[1])?,
        rect: r,
    })
}
pub fn dialog(p: &Path, name: &str, defs: &Defines) -> Result<Dialog> {
    let mut d = None;
    let mut active = false;
    let mut line = String::new();
    for l in text(p)?.lines() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        if d.is_none() {
            let t = toks(l)?;
            if t.len() >= 6 && t[0] == name && t[1] == "DIALOG" {
                let r = rect(&t[t.len() - 4..])?;
                d = Some(Dialog {
                    width: r.w,
                    height: r.h,
                    controls: vec![],
                });
            }
            continue;
        }
        if l == "BEGIN" {
            active = true;
            continue;
        }
        if !active {
            continue;
        }
        let d = d.as_mut().unwrap();
        if l == "END"
            || ["LTEXT", "CONTROL", "PUSHBUTTON", "DEFPUSHBUTTON"]
                .iter()
                .any(|t| l.starts_with(&format!("{t} ")))
        {
            if !line.is_empty() {
                let c = parse_control(&line, defs)?;
                if c.rect.x as u16 + c.rect.w > d.width
                    || c.rect.y as u16 + c.rect.h > d.height
                    || d.controls.len() >= 128
                {
                    return Err("invalid extent".into());
                }
                d.controls.push(c);
            }
            line.clear();
            if l == "END" {
                return Ok(d.clone());
            }
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(l);
    }
    Err("dialog missing or incomplete".into())
}
pub fn topics(p: &Path) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    let mut current = None::<String>;
    for l in text(p)?.lines() {
        let l = l.trim();
        if let Some(name) = l.strip_prefix(".head ") {
            let n = name.trim();
            if n.starts_with("IDH_") || n.starts_with("IDS_") {
                result.entry(n.into()).or_insert_with(String::new);
                current = Some(n.into());
            } else {
                current = None;
            }
            continue;
        }
        if l.starts_with('.') {
            continue;
        }
        if let Some(n) = &current {
            let body = result.get_mut(n).unwrap();
            if body.len() + l.len() < 32768 {
                body.push_str(&l.replace(['%', '^'], ""));
                body.push('\n');
            }
        }
    }
    if result.len() < 10 {
        return Err("original lesson reference missing".into());
    }
    Ok(result)
}
pub fn initial_topic(route: &str) -> Option<&'static str> {
    Some(match route {
        "CHG_RESTART" => "IDH_TUTORIAL_WELCOME",
        "CHG_MENU_GROUP_INTRO" => "IDH_PROG_INTRO",
        "CHG_MENU_MAX_INTRO" => "IDH_MAX_INTRO",
        "CHG_MENU_MENU_INTRO" => "IDH_MENU_INTRO1",
        "CHG_MENU_DLG_CONTROLS_INTRO" => "IDH_BUSYBOX_INTRO",
        "CHG_MENU_FOCUS_INTRO" => "IDH_FOCUS_EXPLAIN",
        "CHG_MENU_CLOSING_INTRO" => "IDH_CLOSE_INTRO",
        "CHG_MENU_MOUSE_INTRO" => "IDH_MOUSE_INTRO1",
        _ => return None,
    })
}
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = vec![];
    let mut line = String::new();
    for p in s.split("\n\n") {
        for word in p.split_whitespace() {
            if line.len() + word.len() + 1 > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
            out.push(String::new());
        }
    }
    out
}
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<[u8; 3]>,
}
pub fn bmp(path: &Path) -> Result<Bitmap> {
    let b = std::fs::read(path)?;
    let u32at = |i: usize| -> Result<u32> {
        Ok(u32::from_le_bytes(
            b.get(i..i + 4).ok_or("bitmap header")?.try_into()?,
        ))
    };
    let u16at = |i: usize| -> Result<u16> {
        Ok(u16::from_le_bytes(
            b.get(i..i + 2).ok_or("bitmap header")?.try_into()?,
        ))
    };
    if b.len() > 65536
        || b.get(0..2) != Some(b"BM")
        || u32at(14)? != 40
        || u16at(26)? != 1
        || u16at(28)? != 4
        || u32at(30)? != 0
    {
        return Err("unsupported lesson bitmap".into());
    }
    let w = u32at(18)? as usize;
    let h = u32at(22)? as usize;
    let off = u32at(10)? as usize;
    if w == 0 || h == 0 || w > 128 || h > 128 || off != 14 + 40 + 16 * 4 {
        return Err("bitmap dimensions".into());
    }
    let pal = b
        .get(54..off)
        .ok_or("bitmap palette")?
        .chunks_exact(4)
        .map(|a| [a[2], a[1], a[0]])
        .collect::<Vec<_>>();
    let stride = ((w * 4 + 31) / 32) * 4;
    let data = b.get(off..off + stride * h).ok_or("bitmap pixels")?;
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let px = data[(h - 1 - y) * stride + x / 2];
            pixels.push(pal[((px >> ((1 - x % 2) * 4)) & 15) as usize]);
        }
    }
    Ok(Bitmap { w, h, pixels })
}
