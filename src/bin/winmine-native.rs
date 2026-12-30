#[path = "../winmine.rs"]
mod winmine;
use std::{error::Error, path::Path};
use winmine::{proof, run};
fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a == ["--proof"] {
        return proof();
    }
    if a.is_empty() || a.len() > 2 || a.len() == 2 && a[1] != "--smoke" {
        return Err("usage: winmine-native WINMINE_SOURCE [--smoke] | --proof".into());
    }
    run(Path::new(&a[0]), a.len() == 2)
}
