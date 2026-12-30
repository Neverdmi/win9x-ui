#[path = "../accessory_clock.rs"]
mod accessory_clock;
use accessory_clock::{read_table, read_title, run};
use std::{error::Error, path::Path};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let smoke = args.len() == 3 && args[2] == "--smoke";
    if args.len() != 2 && !smoke {
        return Err("usage: accessory-clock CLOCKDAT.ASM CLOCK.RC [--smoke]".into());
    }
    let table = read_table(Path::new(&args[0]))?;
    let title = read_title(Path::new(&args[1]))?;
    run(&table, &title, smoke)
}
