#[path = "../control_keyboard.rs"]
mod control_keyboard;
#[path = "../control_resource.rs"]
mod control_resource;
#[path = "../control_x11.rs"]
mod control_x11;
use std::{error::Error, path::Path};
use win31_linux::abi::Defines;
fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 3 || !matches!(args[2].as_str(), "--proof" | "--smoke" | "--x11") {
        return Err("usage: control-keyboard CONTROL.H CONTROL.RC --proof|--smoke|--x11".into());
    }
    let defs = Defines::read(&args[0])?;
    let ids = control_keyboard::Ids::read(&defs).ok_or("missing keyboard IDs")?;
    let dialog = control_resource::load(Path::new(&args[1]), &defs)?;
    control_keyboard::proof(ids)?;
    println!("CONTROL_ORIGINAL_KEYBOARD_PROOF_OK init, scroll bounds, preview, delay inversion, help, cancel, commit, unavailable");
    if args[2] != "--proof" {
        control_x11::run(dialog, ids, args[2] == "--smoke")?;
    }
    Ok(())
}
