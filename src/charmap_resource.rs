//! Runtime reader for external Character Map DLG and string resources.
use std::{collections::BTreeMap, path::Path};
use win31_linux::{abi::Defines, model::Rect};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Debug)]
pub struct Control {
    pub kind: String,
    pub id: u16,
    pub name: String,
    pub rect: Rect,
}
#[derive(Clone, Debug)]
pub struct Dialog {
    pub title: String,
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
    let mut quote = false;
    for c in l.chars() {
        if c == '"' {
            tok.push(c);
            quote = !quote;
        } else if !quote && (c == ',' || c.is_whitespace()) {
            if !tok.is_empty() {
                v.push(std::mem::take(&mut tok));
            }
        } else {
            tok.push(c);
        }
    }
    if quote {
        return Err("unterminated DLG string".into());
    }
    if !tok.is_empty() {
        v.push(tok);
    }
    Ok(v)
}
fn unquote(s: &str) -> Result<String> {
    Ok(s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or("not quoted")?
        .into())
}
fn rect(t: &[String]) -> Result<Rect> {
    let r = t
        .iter()
        .map(|s| s.parse::<u16>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if r.len() != 4 || r.iter().any(|&n| n > 1000) || r[2] == 0 || r[3] == 0 {
        return Err("invalid rectangle".into());
    }
    Ok(Rect {
        x: (r[0] * 2) as i16,
        y: (r[1] * 2) as i16,
        w: r[2] * 2,
        h: r[3] * 2,
    })
}
pub fn dialog(path: &Path, defs: &Defines) -> Result<Dialog> {
    let mut d = None;
    let mut body = false;
    for l in text(path)?.lines() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        let t = toks(l)?;
        if d.is_none() {
            if t.len() >= 6 && t[0].eq_ignore_ascii_case("CharMap") && t[1] == "DIALOG" {
                let r = rect(&t[t.len() - 4..])?;
                d = Some(Dialog {
                    title: String::new(),
                    width: r.w,
                    height: r.h,
                    controls: vec![],
                });
            }
            continue;
        }
        let result = d.as_mut().unwrap();
        if l == "BEGIN" {
            body = true;
            continue;
        }
        if l == "END" && body {
            return Ok(d.unwrap());
        }
        if !body {
            if t[0] == "CAPTION" {
                result.title = unquote(t.get(1).ok_or("missing caption")?)?;
            }
            continue;
        }
        let (name, at) = if matches!(t[0].as_str(), "LTEXT" | "PUSHBUTTON" | "DEFPUSHBUTTON") {
            (unquote(t.get(1).ok_or("missing label")?)?, 2)
        } else if matches!(t[0].as_str(), "COMBOBOX" | "EDITTEXT") {
            (String::new(), 1)
        } else {
            return Err("unsupported CharMap control".into());
        };
        let id = defs
            .resolve(t.get(at).ok_or("missing id")?)
            .ok_or("unknown control id")?;
        let r = rect(t.get(at + 1..at + 5).ok_or("missing coords")?)?;
        if result.controls.len() >= 64
            || r.x as u16 + r.w > result.width
            || r.y as u16 + r.h > result.height
        {
            return Err("invalid control extent".into());
        }
        result.controls.push(Control {
            kind: t[0].clone(),
            id,
            name,
            rect: r,
        });
    }
    Err("CharMap DLG not found".into())
}
pub fn strings(path: &Path, defs: &Defines) -> Result<BTreeMap<u16, String>> {
    let mut v = BTreeMap::new();
    for l in text(path)?.lines() {
        let l = l.trim();
        if !l.starts_with("ID_") && !l.starts_with("IDS_") {
            continue;
        }
        let t = toks(l)?;
        if t.len() == 2 && t[1].starts_with('"') {
            if let Some(id) = defs.resolve(&t[0]) {
                v.insert(id, unquote(&t[1])?);
            }
        }
    }
    Ok(v)
}
