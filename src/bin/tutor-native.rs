#[path = "../tutor_abi.rs"]
mod tutor_abi;
#[path = "../tutor_resource.rs"]
mod tutor_resource;
#[path = "../tutor_x11.rs"]
mod tutor_x11;
use win31_linux::abi::Defines;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() != 2 || !matches!(a[1].as_str(), "--proof" | "--smoke" | "--x11") {
        return Err("usage: tutor-native TUTOR_SOURCE_DIR --proof|--smoke|--x11".into());
    }
    let p = std::path::Path::new(&a[0]);
    let defs = Defines::read(p.join("DIALOGS.H"))?;
    let menu_defs = Defines::read(p.join("MENU.H"))?;
    let help = Defines::read(p.join("HELP.H"))?;
    let dlg = p.join("messages/usa/DIALOGS.DLG");
    let menu = tutor_resource::dialog(&dlg, "IDDLG_MENU", &defs)?;
    let instr = tutor_resource::dialog(&dlg, "IDDLG_INSTRUCTIONS", &defs)?;
    let topics = tutor_resource::topics(&p.join("database/WINTUTOR.REF"))?;
    let bmp = tutor_resource::bmp(&p.join("database/bmpref/ESC.BMP"))?;
    for (_, v) in tutor_abi::ROUTES {
        if let Some(topic) = tutor_resource::initial_topic(v) {
            if topics.get(topic).is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("missing original topic {topic}").into());
            }
        }
    }
    tutor_abi::proof(&defs, &menu_defs, &help)?;
    println!("TUTOR_ORIGINAL_PROOF_OK 10 routes, cue, cancel, instructions and cleanup; topics={} controls={}/{}",topics.len(),menu.controls.len(),instr.controls.len());
    if a[1] != "--proof" {
        tutor_x11::run(
            menu,
            instr,
            topics,
            bmp,
            &defs,
            &menu_defs,
            a[1] == "--smoke",
        )?;
    }
    Ok(())
}
