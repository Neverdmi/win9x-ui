#[path = "../chooser_abi.rs"]
mod chooser_abi;
use chooser_abi::{proof, ChooserIds};
use win31_linux::abi::Defines;
use win31_linux::dialog::read_dialog;
use win31_linux::resource::read_menu;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let menu_mode = args.len() == 5 && args[3] == "--menu";
    let smoke = args.len() == 4 && args[3] == "--smoke";
    if args.len() != 3 && !menu_mode && !smoke {
        return Err(
            "usage: chooser-native PROGMAN.H PMDLG.H PROGMAN.DLG [--smoke | --menu PROGMAN.RC]"
                .into(),
        );
    }
    let defs = Defines::read(&args[1])?;
    let prog = Defines::read(&args[0])?;
    let ids = ChooserIds::from_headers(&prog, &defs).ok_or("missing control identifiers")?;
    let dialog = read_dialog(&args[2], "CHOOSERDLG")?;
    proof(ids)?;
    let state = |commands: &[u16]| {
        chooser_abi::exercise(ids, ids.type_item, true, 0, commands)
            .pop()
            .unwrap()
    };
    if menu_mode {
        let menu = read_menu(&args[4], "PROGMANMENU")?;
        let new_id = prog
            .resolve("IDM_NEW")
            .ok_or("missing new-object command")?;
        win31_linux::x11::run_with(menu, prog, false, |msg| {
            if msg.wparam != new_id {
                return Ok(false);
            }
            win31_linux::x11::run_chooser(
                dialog.clone(),
                Defines::read(&args[1])?,
                ids,
                false,
                state,
            )?;
            Ok(true)
        })
    } else {
        win31_linux::x11::run_chooser(dialog, defs, ids, smoke, state)
    }
}
