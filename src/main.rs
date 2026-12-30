use std::error::Error;
use win31_linux::abi::Defines;
use win31_linux::resource::{read_menu, Entry};
fn print_entries(entries: &[Entry], depth: usize, ids: &Defines) {
    let pad = "  ".repeat(depth);
    for entry in entries {
        match entry {
            Entry::Popup { label, entries } => {
                println!("{pad}popup {label:?}");
                print_entries(entries, depth + 1, ids);
            }
            Entry::Item {
                label,
                command,
                enabled,
                ..
            } => println!(
                "{pad}item {command} {label:?} enabled={enabled} id={:?}",
                ids.resolve(command)
            ),
            Entry::Separator => println!("{pad}separator"),
        }
    }
}
fn usage() {
    eprintln!("usage: win31-linux <inspect|x11|smoke> --rc FILE --menu RESOURCE [--header FILE]");
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let Some(mode) = args.next() else {
        usage();
        return Err("missing mode".into());
    };
    if mode == "--help" || mode == "-h" {
        usage();
        return Ok(());
    }
    let (mut rc, mut resource, mut header) = (None, None, None);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or("missing option value")?;
        match flag.as_str() {
            "--rc" if rc.is_none() => rc = Some(value),
            "--menu" if resource.is_none() => resource = Some(value),
            "--header" if header.is_none() => header = Some(value),
            _ => return Err(format!("unknown or repeated option {flag}").into()),
        }
    }
    let menu = read_menu(
        rc.ok_or("missing --rc")?,
        &resource.ok_or("missing --menu")?,
    )?;
    let ids = match header {
        Some(path) => Defines::read(path)?,
        None => Defines::default(),
    };
    match mode.as_str() {
        "inspect" => {
            println!("resource {}", menu.resource);
            print_entries(&menu.entries, 0, &ids);
            Ok(())
        }
        "x11" | "smoke" => {
            #[cfg(feature = "x11")]
            {
                win31_linux::x11::run(menu, ids, mode == "smoke")
            }
            #[cfg(not(feature = "x11"))]
            {
                let _ = menu;
                Err("x11 feature disabled".into())
            }
        }
        _ => {
            usage();
            Err("invalid mode".into())
        }
    }
}
