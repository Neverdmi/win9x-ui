#[path = "../accessory_notepad.rs"]
mod accessory_notepad;
use accessory_notepad::{proof, read_input, run_x11, Session};
use std::{error::Error, path::Path};
use win31_linux::resource::read_menu;
fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a == ["--proof"] {
        return proof();
    }
    if a.is_empty() {
        return Err("usage: accessory-notepad NOTEPAD.RC [--input FILE] [--out NEW_FILE] [--smoke] | --proof".into());
    }
    let menu = read_menu(&a[0], "ID_MENUBAR")?;
    let mut input = None;
    let mut output = None;
    let mut smoke = false;
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "--input" if i + 1 < a.len() => {
                input = Some(a[i + 1].clone());
                i += 1;
            }
            "--out" if i + 1 < a.len() => {
                output = Some(a[i + 1].clone());
                i += 1;
            }
            "--smoke" => smoke = true,
            _ => return Err("unknown option".into()),
        }
        i += 1;
    }
    let data = if smoke {
        b"One two\r\nthree TWO\r\n".to_vec()
    } else if let Some(ref p) = input {
        read_input(Path::new(p))?
    } else {
        vec![]
    };
    let title = input
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    let time = std::process::Command::new("date")
        .arg("+%I:%M%p")
        .output()?;
    let date = std::process::Command::new("date")
        .arg("+%m/%d/%y")
        .output()?;
    let ses = Session::new(
        data,
        title,
        String::from_utf8_lossy(&time.stdout).trim(),
        String::from_utf8_lossy(&date.stdout).trim(),
    )?;
    run_x11(ses, menu, output.as_deref().map(Path::new), smoke)
}
