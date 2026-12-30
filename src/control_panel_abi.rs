//! Resource-backed Rust applet catalog. No compiled Windows implementation.
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub struct CplInfo {
    pub icon: i32,
    pub data: isize,
}
#[derive(Debug, Clone)]
pub struct Applet {
    pub id: CplInfo,
    pub name: String,
    pub info: String,
    pub help_context: u32,
    pub help_file: String,
}

pub struct Session {
    pub entries: Vec<Applet>,
}
impl Session {
    pub fn open(strings: BTreeMap<u16, String>, network: bool) -> Result<Self, String> {
        // Two rows of classic Control Panel applets, in catalog display order.
        // The unsupported sound extension is not installed in this session.
        const ORDER: [u16; 10] = [0, 2, 4, 6, 8, 5, 1, 3, 7, 10];
        let mut entries = Vec::new();
        for child in ORDER.into_iter().filter(|child| *child != 10 || network) {
            let name = strings
                .get(&(48 + child))
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("Missing applet name {child}"))?
                .clone();
            let info = strings
                .get(&(600 + child))
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("Missing applet description {child}"))?
                .clone();
            entries.push(Applet {
                id: CplInfo {
                    icon: i32::from(24 + child),
                    data: isize::try_from(child).unwrap(),
                },
                name,
                info,
                help_context: u32::from(5000 + child),
                help_file: "control.hlp".into(),
            });
        }
        Ok(Self { entries })
    }
    pub fn launch(&self, index: usize) -> Result<i32, String> {
        let item = self.entries.get(index).ok_or("index out of bounds")?;
        i32::try_from(item.id.data).map_err(|_| "invalid applet route".into())
    }
    pub fn finish(self) -> Result<(), String> {
        // The catalog owns only Rust strings and numbers. Validate it before
        // releasing the resource-backed session; no external state exists.
        if self.entries.is_empty() || self.entries.iter().any(|item| item.name.is_empty()) {
            return Err("invalid applet session".into());
        }
        Ok(())
    }
}
