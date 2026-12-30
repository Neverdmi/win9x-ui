//! Host-side representation of a menu WM_COMMAND. This is a C ABI boundary,
//! not a binary emulator for segmented Win16 pointers.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const WM_COMMAND: u16 = 0x0111;
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuMessage {
    pub message: u16,
    pub wparam: u16,
    pub lparam: u32,
}
impl MenuMessage {
    pub fn command(id: u16) -> Self {
        Self {
            message: WM_COMMAND,
            wparam: id,
            lparam: 0,
        }
    }
}
#[derive(Default, Debug)]
pub struct Defines(BTreeMap<String, String>);
fn number(token: &str) -> Option<u16> {
    let token = token.trim_matches(|c| c == '(' || c == ')');
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16).ok()
    } else {
        token.parse().ok()
    }
}
impl Defines {
    pub fn parse(text: &str) -> Self {
        let mut m = BTreeMap::new();
        for line in text.lines() {
            let mut s = line.trim().split_whitespace();
            if s.next() != Some("#define") {
                continue;
            }
            let (Some(name), Some(value)) = (s.next(), s.next()) else {
                continue;
            };
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            if number(value).is_some()
                || value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                m.insert(name.into(), value.into());
            }
        }
        Self(m)
    }
    pub fn read(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let f = fs::read(path)?;
        if f.len() > 1024 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "header limit",
            ));
        }
        Ok(Self::parse(&String::from_utf8_lossy(&f)))
    }
    pub fn resolve(&self, symbol: &str) -> Option<u16> {
        let mut s = symbol;
        for _ in 0..16 {
            if let Some(n) = number(s) {
                return Some(n);
            }
            s = self.0.get(s)?;
        }
        None
    }
    pub fn message(&self, symbol: &str) -> Option<MenuMessage> {
        self.resolve(symbol).map(MenuMessage::command)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_source_symbol() {
        let d = Defines::parse("#define ID_ALIAS ID_ACT\n#define ID_ACT 0x42\n");
        assert_eq!(
            d.message("ID_ALIAS"),
            Some(MenuMessage {
                message: WM_COMMAND,
                wparam: 66,
                lparam: 0
            })
        );
    }
    #[test]
    fn cyclic_and_unknown_return_none() {
        let d = Defines::parse("#define A B\n#define B A\n");
        assert_eq!(d.resolve("A"), None);
        assert_eq!(d.resolve("UNKNOWN"), None);
    }
}
