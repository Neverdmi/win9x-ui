use std::fmt;
use std::fs;
use std::path::Path;

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 16;
const MAX_ENTRIES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Popup {
        label: String,
        entries: Vec<Entry>,
    },
    Item {
        label: String,
        command: String,
        enabled: bool,
        flags: Vec<String>,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub resource: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug)]
pub struct ResourceError(pub String);
impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for ResourceError {}
fn err(line: usize, what: &str) -> ResourceError {
    ResourceError(format!("RC line {}: {}", line + 1, what))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Quoted(String),
    Comma,
}
impl Token {
    fn word(&self, s: &str) -> bool {
        matches!(self, Self::Word(w) if w.eq_ignore_ascii_case(s))
    }
}
fn lex(text: &str) -> Result<Vec<Vec<Token>>, ResourceError> {
    let mut result = Vec::new();
    let mut comment = false;
    for (n, line) in text.lines().enumerate() {
        let mut chars = line.chars().peekable();
        let mut tokens = Vec::new();
        while let Some(c) = chars.next() {
            if comment {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    comment = false;
                }
                continue;
            }
            if c.is_whitespace() {
                continue;
            }
            if c == '/' && chars.peek() == Some(&'/') {
                break;
            }
            if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                comment = true;
                continue;
            }
            match c {
                ',' => tokens.push(Token::Comma),
                '{' | '}' => tokens.push(Token::Word(c.to_string())),
                '"' => {
                    let mut word = String::new();
                    let mut closed = false;
                    while let Some(k) = chars.next() {
                        if k == '"' {
                            if chars.peek() == Some(&'"') {
                                chars.next();
                                word.push('"');
                            } else {
                                closed = true;
                                break;
                            }
                        } else if k == '\\' {
                            let e = chars
                                .next()
                                .ok_or_else(|| err(n, "incomplete string escape"))?;
                            match e {
                                't' => word.push('\t'),
                                'n' => word.push('\n'),
                                'r' => word.push('\r'),
                                '\\' => word.push('\\'),
                                '"' => word.push('"'),
                                _ => {
                                    word.push('\\');
                                    word.push(e);
                                }
                            }
                        } else {
                            word.push(k);
                        }
                    }
                    if !closed {
                        return Err(err(n, "unterminated string"));
                    }
                    tokens.push(Token::Quoted(word));
                }
                _ => {
                    let mut word = c.to_string();
                    while let Some(&k) = chars.peek() {
                        if k.is_whitespace() || matches!(k, ',' | '{' | '}' | '"' | '/') {
                            break;
                        }
                        word.push(chars.next().unwrap());
                    }
                    tokens.push(Token::Word(word));
                }
            }
        }
        result.push(tokens);
    }
    if comment {
        return Err(ResourceError("unterminated block comment".into()));
    }
    Ok(result)
}

fn skip(lines: &[Vec<Token>], pos: &mut usize) {
    while *pos < lines.len()
        && (lines[*pos].is_empty()
            || matches!(lines[*pos].first(), Some(Token::Word(w)) if w.starts_with('#')))
    {
        *pos += 1;
    }
}
fn open_block(lines: &[Vec<Token>], pos: &mut usize) -> Result<(), ResourceError> {
    skip(lines, pos);
    if let Some(t) = lines.get(*pos).and_then(|x| x.first()) {
        if t.word("BEGIN") || t.word("{") {
            *pos += 1;
            return Ok(());
        }
    }
    Err(err(*pos, "expected BEGIN"))
}
fn block(
    lines: &[Vec<Token>],
    pos: &mut usize,
    depth: usize,
    count: &mut usize,
) -> Result<Vec<Entry>, ResourceError> {
    if depth > MAX_DEPTH {
        return Err(err(*pos, "menu nesting limit"));
    }
    let mut entries = Vec::new();
    loop {
        skip(lines, pos);
        let row = lines.get(*pos).ok_or_else(|| err(*pos, "expected END"))?;
        let n = *pos;
        *pos += 1;
        if row[0].word("END") || row[0].word("}") {
            return Ok(entries);
        }
        *count += 1;
        if *count > MAX_ENTRIES {
            return Err(err(n, "menu entry limit"));
        }
        if row[0].word("POPUP") {
            let label = match row.get(1) {
                Some(Token::Quoted(s)) => s.clone(),
                _ => return Err(err(n, "POPUP missing label")),
            };
            if !row.iter().any(|t| t.word("BEGIN") || t.word("{")) {
                open_block(lines, pos)?;
            }
            let children = block(lines, pos, depth + 1, count)?;
            entries.push(Entry::Popup {
                label,
                entries: children,
            });
        } else if row[0].word("MENUITEM") {
            if row.get(1).is_some_and(|t| t.word("SEPARATOR")) {
                entries.push(Entry::Separator);
                continue;
            }
            let label = match row.get(1) {
                Some(Token::Quoted(s)) => s.clone(),
                _ => return Err(err(n, "MENUITEM missing label")),
            };
            let words: Vec<_> = row[2..]
                .iter()
                .filter_map(|t| match t {
                    Token::Word(w) => Some(w.clone()),
                    _ => None,
                })
                .collect();
            let command = words
                .first()
                .ok_or_else(|| err(n, "MENUITEM missing command"))?
                .clone();
            let flags = words[1..].to_vec();
            let enabled = !flags
                .iter()
                .any(|s| s.eq_ignore_ascii_case("GRAYED") || s.eq_ignore_ascii_case("INACTIVE"));
            entries.push(Entry::Item {
                label,
                command,
                enabled,
                flags,
            });
        } else {
            return Err(err(n, "unsupported MENU statement"));
        }
    }
}

pub fn parse_menu(text: &str, resource: &str) -> Result<Menu, ResourceError> {
    if text.len() > MAX_BYTES {
        return Err(ResourceError("RC limit exceeded".into()));
    }
    let lines = lex(text)?;
    let mut pos = lines
        .iter()
        .position(|r| r.len() >= 2 && r[0].word(resource) && r[1].word("MENU"))
        .ok_or_else(|| ResourceError(format!("MENU resource {resource} not found")))?;
    let inline = lines[pos].iter().any(|t| t.word("BEGIN") || t.word("{"));
    pos += 1;
    if !inline {
        open_block(&lines, &mut pos)?;
    }
    let entries = block(&lines, &mut pos, 1, &mut 0)?;
    Ok(Menu {
        resource: resource.into(),
        entries,
    })
}

pub fn read_menu(
    path: impl AsRef<Path>,
    resource: &str,
) -> Result<Menu, Box<dyn std::error::Error>> {
    // Legacy RC files may use ANSI rather than UTF-8; preserve ASCII and map
    // the remaining bytes directly as a first-pass Latin-1 fallback.
    let data = fs::read(path)?;
    if data.len() > MAX_BYTES {
        return Err(ResourceError("RC limit exceeded".into()).into());
    }
    let text = String::from_utf8(data.clone())
        .unwrap_or_else(|_| data.into_iter().map(char::from).collect());
    Ok(parse_menu(&text, resource)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_resource_and_legacy_missing_comma() {
        let m = parse_menu("OTHER MENU\nBEGIN\nMENUITEM \"x\" 1\nEND\nMAIN MENU PRELOAD\nBEGIN\nPOPUP \"&Project\"\nBEGIN\nMENUITEM \"&Thing\\tF2\" ID_THING, GRAYED\nMENUITEM SEPARATOR\nMENUITEM \"Two\", 42\nEND\nEND\n", "MAIN").unwrap();
        assert_eq!(m.entries.len(), 1);
        let Entry::Popup { entries, .. } = &m.entries[0] else {
            panic!()
        };
        assert_eq!(
            entries[0],
            Entry::Item {
                label: "&Thing\tF2".into(),
                command: "ID_THING".into(),
                enabled: false,
                flags: vec!["GRAYED".into()]
            }
        );
        assert_eq!(entries[1], Entry::Separator);
    }
    #[test]
    fn missing_end_fails() {
        assert!(parse_menu("MAIN MENU\nBEGIN\nPOPUP \"No\"\nBEGIN\n", "MAIN").is_err());
    }
    #[test]
    fn nested_and_comments() {
        let m = parse_menu("/* comment */\nMAIN MENU\n{\nPOPUP \"A\" {\nPOPUP \"B\"\nBEGIN\nMENUITEM \"C\", CMD // comment\nEND\n}\n}\n", "MAIN").unwrap();
        let Entry::Popup { entries, .. } = &m.entries[0] else {
            panic!()
        };
        assert!(matches!(entries[0], Entry::Popup { .. }));
    }
}
