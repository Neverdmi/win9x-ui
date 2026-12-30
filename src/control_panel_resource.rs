//! Bounded runtime loader for external Control Panel resource strings and ICOs.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use win31_linux::abi::Defines;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn read_text(p: &Path) -> Result<String> {
    let b = std::fs::read(p)?;
    if b.len() > 1024 * 1024 {
        return Err("resource text too large".into());
    }
    Ok(b.into_iter().map(char::from).collect())
}
fn plus(expr: &str, defs: &Defines) -> Option<u16> {
    expr.split('+')
        .try_fold(0u16, |v, s| v.checked_add(defs.resolve(s.trim())?))
}
pub fn strings(path: &Path, defs: &Defines) -> Result<BTreeMap<u16, String>> {
    let mut out = BTreeMap::new();
    let mut comment = false;
    let mut skip_sound = false;
    for line in read_text(path)?.lines() {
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
        if line == "#ifdef SOUNDAPP" {
            skip_sound = true;
            continue;
        }
        if skip_sound {
            if line == "#endif" {
                skip_sound = false;
            }
            continue;
        }
        let Some(i) = line.find('"') else { continue };
        let lhs = line[..i].trim().trim_end_matches(',').trim();
        if !matches!(
            lhs.split('+').next().map(str::trim),
            Some("CHILDREN" | "INFO" | "INITS")
        ) {
            continue;
        }
        let Some(id) = plus(lhs, defs) else {
            return Err(format!("unknown string expression {lhs}").into());
        };
        let tail = &line[i + 1..];
        let n = tail.find('"').ok_or("unfinished resource string")?;
        let value = tail[..n].to_owned();
        if value.len() > 4096 || out.insert(id, value).is_some() {
            return Err("duplicate/long resource string".into());
        }
    }
    if out.is_empty() {
        return Err("no applet resource strings".into());
    }
    Ok(out)
}
pub fn icon_paths(src: &Path, rc: &Path, defs: &Defines) -> Result<BTreeMap<u16, PathBuf>> {
    let mut out = BTreeMap::new();
    for line in read_text(rc)?.lines() {
        let t = line.split_ascii_whitespace().collect::<Vec<_>>();
        if t.len() != 4 || t[1] != "ICON" || t[2] != "PRELOAD" {
            continue;
        }
        let Some(id) = defs.resolve(t[0]) else {
            continue;
        };
        let name = t[3].trim_matches('"');
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
            || !name.to_ascii_lowercase().ends_with(".ico")
        {
            return Err("unsafe icon path".into());
        }
        // DOS source file names are case-insensitive; native Linux may not be.
        let mut candidate = None;
        for ent in std::fs::read_dir(src)? {
            let ent = ent?;
            if ent.file_name().to_string_lossy().eq_ignore_ascii_case(name)
                && ent.file_type()?.is_file()
            {
                if candidate.replace(ent.path()).is_some() {
                    return Err("ambiguous icon path".into());
                }
            }
        }
        if let Some(p) = candidate {
            out.insert(id, p);
        }
    }
    Ok(out)
}
#[derive(Debug, Clone)]
pub struct Icon {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Option<[u8; 3]>>,
}
fn u16at(b: &[u8], n: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(n..n + 2).ok_or("ICO short")?.try_into()?,
    ))
}
fn u32at(b: &[u8], n: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(n..n + 4).ok_or("ICO short")?.try_into()?,
    ))
}
pub fn load_icon(p: &Path) -> Result<Icon> {
    let b = std::fs::read(p)?;
    if b.len() > 1024 * 1024 || u16at(&b, 0)? != 0 || u16at(&b, 2)? != 1 {
        return Err("unsupported ICO".into());
    }
    let count = usize::from(u16at(&b, 4)?);
    if !(1..=16).contains(&count) {
        return Err("invalid ICO directory".into());
    }
    // Pick original 16-color image where available, else mono.
    let mut chosen = None;
    for i in 0..count {
        let e = 6 + i * 16;
        let hdr = b.get(e..e + 16).ok_or("ICO directory truncated")?;
        let w = usize::from(hdr[0]);
        let h = usize::from(hdr[1]);
        let size = u32at(&b, e + 8)? as usize;
        let off = u32at(&b, e + 12)? as usize;
        let Some(img) = b.get(off..off.checked_add(size).ok_or("ICO range overflow")?) else {
            return Err("ICO image range".into());
        };
        if w == 0
            || h == 0
            || w > 64
            || h > 64
            || u32at(img, 0)? != 40
            || u32at(img, 4)? as usize != w
            || u32at(img, 8)? as usize != h * 2
            || u16at(img, 12)? != 1
            || u32at(img, 16)? != 0
        {
            continue;
        }
        let bits = usize::from(u16at(img, 14)?);
        if bits != 1 && bits != 4 && bits != 8 {
            continue;
        }
        if chosen.as_ref().is_none_or(|(old, _, _, _)| bits > *old) {
            chosen = Some((bits, w, h, img));
        }
    }
    let (bits, w, h, img) = chosen.ok_or("no supported original ICO image")?;
    let num = (u32at(img, 32)? as usize).max(1 << bits);
    if num > 256 {
        return Err("palette size".into());
    }
    let raw = img.get(40..40 + 4 * num).ok_or("ICO palette truncated")?;
    let pal = raw
        .chunks_exact(4)
        .map(|a| [a[2], a[1], a[0]])
        .collect::<Vec<_>>();
    let stride = ((w * bits + 31) / 32) * 4;
    let mask_stride = ((w + 31) / 32) * 4;
    let xor = img
        .get(40 + 4 * num..40 + 4 * num + stride * h)
        .ok_or("ICO XOR truncated")?;
    let and = img
        .get(40 + 4 * num + stride * h..40 + 4 * num + (stride + mask_stride) * h)
        .ok_or("ICO AND truncated")?;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = h - 1 - y;
        for x in 0..w {
            let mask = (and[row * mask_stride + x / 8] >> (7 - x % 8)) & 1;
            let index = match bits {
                1 => (xor[row * stride + x / 8] >> (7 - x % 8)) & 1,
                4 => (xor[row * stride + x / 2] >> ((1 - x % 2) * 4)) & 15,
                _ => xor[row * stride + x],
            };
            pixels.push(if mask != 0 {
                None
            } else {
                Some(*pal.get(index as usize).ok_or("ICO color index")?)
            });
        }
    }
    Ok(Icon {
        width: w,
        height: h,
        pixels,
    })
}
