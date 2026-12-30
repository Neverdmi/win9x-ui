#[path = "../chooser_abi.rs"]
mod chooser_abi;
use chooser_abi::{proof, ChooserIds};
use win31_linux::abi::Defines;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths: Vec<_> = std::env::args().skip(1).collect();
    if paths.len() != 2 {
        return Err("usage: chooser-proof PROGMAN.H PMDLG.H".into());
    }
    let ids = ChooserIds::from_headers(&Defines::read(&paths[0])?, &Defines::read(&paths[1])?)
        .ok_or("missing control identifiers")?;
    proof(ids)?;
    println!("ORIGINAL_CHOOSER_HANDLER_PROOF_OK (3 scenarios; external native C object)");
    Ok(())
}
