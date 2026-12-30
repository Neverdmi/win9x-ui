#[path = "../accessory_calc.rs"]
mod accessory_calc;
use accessory_calc::{proof, run_x11, Resources, Session};
use std::{error::Error, path::Path};
use win31_linux::{dialog::read_dialog, resource::read_menu};
fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() < 2 || a.len() > 3 {
        return Err("usage: accessory-calc CALC.RC CALC.DLG [--proof|--smoke|--scientific]".into());
    }
    let r = Resources::read(Path::new(&a[0]), Path::new(&a[1]))?;
    if a.get(2).is_some_and(|s| s == "--proof") {
        return proof(r);
    }
    let sci = a.get(2).is_some_and(|s| s == "--scientific");
    let smoke = a.get(2).is_some_and(|s| s == "--smoke");
    let session = Session::new(r, sci)?;
    run_x11(
        session,
        read_menu(&a[0], "SM")?,
        read_dialog(&a[1], "SC")?,
        smoke,
    )
}
