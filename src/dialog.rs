use std::error::Error;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DluRect {
    pub x: i16,
    pub y: i16,
    pub w: u16,
    pub h: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub label: String,
    pub id: String,
    pub class: String,
    pub style: String,
    pub rect: DluRect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub resource: String,
    pub caption: String,
    pub rect: DluRect,
    pub controls: Vec<Control>,
}

fn quoted(s: &str) -> Result<String, String> {
    let s = s.trim();
    if !s.starts_with('"') || !s.ends_with('"') || s.len() < 2 {
        return Err(format!("expected quoted string: {s}"));
    }
    Ok(s[1..s.len() - 1].replace("\"\"", "\""))
}
fn fields(s: &str) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    let mut buf = String::new();
    let mut in_string = false;
    for ch in s.chars() {
        if ch == '"' {
            in_string = !in_string;
            buf.push(ch);
        } else if ch == ',' && !in_string {
            result.push(buf.trim().into());
            buf.clear();
        } else {
            buf.push(ch);
        }
    }
    if in_string {
        return Err("unterminated dialog string".into());
    }
    result.push(buf.trim().into());
    Ok(result)
}
fn rect(f: &[String]) -> Result<DluRect, String> {
    if f.len() != 4 {
        return Err("expected four dialog coordinates".into());
    }
    let num = |s: &str| {
        s.parse::<i16>()
            .map_err(|_| format!("invalid coordinate {s}"))
    };
    let (x, y, w, h) = (num(&f[0])?, num(&f[1])?, num(&f[2])?, num(&f[3])?);
    if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
        return Err("dialog coordinate limit".into());
    }
    Ok(DluRect {
        x,
        y,
        w: w as u16,
        h: h as u16,
    })
}
pub fn parse_dialog(text: &str, name: &str) -> Result<Dialog, String> {
    if text.len() > 1024 * 1024 {
        return Err("DLG size limit".into());
    }
    let mut lines = text.lines();
    let header = lines
        .find(|l| {
            let mut t = l.split_whitespace();
            t.next().is_some_and(|s| s.eq_ignore_ascii_case(name))
                && t.next().is_some_and(|s| s.eq_ignore_ascii_case("DIALOG"))
        })
        .ok_or("DIALOG resource not found")?;
    let mut loc = fields(header)?;
    if loc.len() != 4 {
        return Err("unsupported dialog header".into());
    }
    loc[0] = loc[0].split_whitespace().last().ok_or("missing x")?.into();
    let mut result = Dialog {
        resource: name.into(),
        caption: name.into(),
        rect: rect(&loc)?,
        controls: vec![],
    };
    let mut began = false;
    for line in lines {
        let l = line.trim();
        if l.is_empty() || l.starts_with("//") {
            continue;
        }
        if l.eq_ignore_ascii_case("BEGIN") || l == "{" {
            began = true;
            continue;
        }
        if l.eq_ignore_ascii_case("END") || l == "}" {
            return if began {
                Ok(result)
            } else {
                Err("dialog missing BEGIN".into())
            };
        }
        if !began {
            if let Some(s) = l.strip_prefix("CAPTION") {
                result.caption = quoted(s)?;
            }
            continue;
        }
        if let Some(s) = l.strip_prefix("CONTROL") {
            let f = fields(s)?;
            if f.len() != 8 {
                return Err("unsupported CONTROL fields".into());
            }
            if result.controls.len() >= 256 {
                return Err("control limit".into());
            }
            result.controls.push(Control {
                label: quoted(&f[0])?,
                id: f[1].clone(),
                class: quoted(&f[2])?,
                style: f[3].clone(),
                rect: rect(&f[4..])?,
            });
        } else {
            return Err(format!("unsupported dialog control: {l}"));
        }
    }
    Err("dialog missing END".into())
}
pub fn read_dialog(path: impl AsRef<Path>, name: &str) -> Result<Dialog, Box<dyn Error>> {
    let b = fs::read(path)?;
    if b.len() > 1024 * 1024 {
        return Err("DLG size limit".into());
    }
    let text =
        String::from_utf8(b.clone()).unwrap_or_else(|_| b.into_iter().map(char::from).collect());
    parse_dialog(&text, name).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_control_coordinates_and_separators() {
        let d=parse_dialog("ASK DIALOG LOADONCALL 10,20,100,60\nCAPTION \"Question\"\nBEGIN\nCONTROL \"Some, text\", ID_TEST, \"button\", BS_PUSHBUTTON | WS_CHILD, 5,6,20,8\nEND","ASK").unwrap();
        assert_eq!(d.rect.w, 100);
        assert_eq!(d.controls[0].label, "Some, text");
        assert_eq!(d.controls[0].rect.x, 5);
    }
}
