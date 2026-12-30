#[path = "../charmap_abi.rs"]
mod charmap_abi;
#[path = "../charmap_resource.rs"]
mod charmap_resource;
#[path = "../charmap_x11.rs"]
mod charmap_x11;
use win31_linux::abi::Defines;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() != 2 || !matches!(a[1].as_str(), "--proof" | "--smoke" | "--x11") {
        return Err("usage: charmap-native CHARMAP_SOURCE_DIR --proof|--smoke|--x11".into());
    }
    let p = std::path::Path::new(&a[0]);
    let defs = Defines::read(p.join("CMDLG.H"))?;
    let ids = charmap_abi::Ids::read(&defs).ok_or("missing IDs")?;
    let d = charmap_resource::dialog(&p.join("messages/usa/CHARMAP.DLG"), &defs)?;
    let s = charmap_resource::strings(&p.join("messages/usa/CHARMAP.RC"), &defs)?;
    let rtf = s.get(&ids.rtf).ok_or("missing original RTF name")?;
    charmap_abi::proof(ids, rtf)?;
    println!("CHARMAP_ORIGINAL_PROOF_OK grid cells, clamping, selection and RTF escaping, whole copy, empty/failure");
    charmap_abi::init(ids, rtf);
    if a[1] != "--proof" {
        charmap_x11::run(d, ids, s, a[1] == "--smoke")?;
    }
    Ok(())
}
