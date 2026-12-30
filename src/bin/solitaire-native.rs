#[path = "../solitaire.rs"]
mod solitaire;
use solitaire::{proof, run};
use std::{error::Error, path::Path};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        return proof();
    }
    if args.is_empty() {
        return Err(
            "usage: solitaire-native SOL_SOURCE [--smoke] [--draw-one] [--seed N] | --proof".into(),
        );
    }
    let mut smoke = false;
    let mut deal = 3;
    let mut seed = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--smoke" => smoke = true,
            "--draw-one" => deal = 1,
            "--seed" if i + 1 < args.len() => {
                i += 1;
                seed = Some(args[i].parse()?);
            }
            _ => return Err("unknown option".into()),
        }
        i += 1
    }
    run(Path::new(&args[0]), seed, deal, smoke)
}
