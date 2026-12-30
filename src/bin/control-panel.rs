#[path = "../control_panel_abi.rs"]
mod control_panel_abi;
#[path = "../control_panel_modern.rs"]
mod control_panel_modern;
#[path = "../control_panel_resource.rs"]
mod control_panel_resource;
#[path = "../control_panel_x11.rs"]
mod control_panel_x11;
use std::{error::Error, path::Path};
use win31_linux::{abi::Defines, model::State, resource::read_menu};
fn main() -> Result<(), Box<dyn Error>> {
    let a = std::env::args_os().skip(1).collect::<Vec<_>>();
    if a.len() == 1 && a[0] == "--settings" {
        return control_panel_x11::modern_window(0);
    }
    if a.len() < 2 || a.len() > 3 {
        return Err(
            "usage: control-panel WIN31_SOURCE_ROOT --proof|--smoke|--x11 [KEYBOARD_NATIVE_ELF]"
                .into(),
        );
    }
    let mode = a[1].to_str().ok_or("invalid mode")?;
    if !matches!(mode, "--proof" | "--smoke" | "--x11") || (a.len() == 3 && mode != "--x11") {
        return Err("invalid mode/argument count".into());
    }
    let control = Path::new(&a[0]).join("core/shell/control");
    let shell = Path::new(&a[0]).join("core/shell/cpl");
    let defs = Defines::read(control.join("CONTROL.H"))?;
    let shell_defs = Defines::read(shell.join("CPL_DEFS.H"))?;
    let strings =
        control_panel_resource::strings(&control.join("messages/usa/CONTROL.MSG"), &defs)?;
    let title = strings
        .get(&(defs.resolve("INITS").ok_or("missing title constant")? + 1))
        .ok_or("missing original caption")?
        .clone();
    let icon_paths = control_panel_resource::icon_paths(
        &control,
        &control.join("messages/usa/CONTROL.RC"),
        &defs,
    )?;
    let keyboard_id = i32::from(
        defs.resolve("CHILD_KEYBOARD")
            .ok_or("missing original keyboard child id")?,
    );
    let network_id = isize::from(
        defs.resolve("CHILD_NETWORK")
            .ok_or("missing original network id")? as i16,
    );
    if mode == "--proof" {
        // Exercise original enabled/disabled enumeration in this order:
        // the historical table disables the network applet persistently.
        let all = control_panel_abi::Session::open(strings.clone(), true)?;
        if !all.entries.iter().any(|a| a.id.data == network_id) {
            return Err("enabled registry missing network".into());
        }
        let all_count = all.entries.len();
        for i in 0..all.entries.len() {
            all.launch(i)?;
        }
        all.finish()?;
        let partial = control_panel_abi::Session::open(strings.clone(), false)?;
        if !partial.entries.iter().all(|a| a.id.data != network_id)
            || partial.entries.len() + 1 != all_count
        {
            return Err("disabled network filtering failed".into());
        }
        for i in 0..partial.entries.len() {
            partial.launch(i)?;
        }
        partial.finish()?;
        println!("CONTROL_PANEL_ORIGINAL_CPL_PROOF_OK enabled={} filtered={} all dispatch routes verified",all_count,all_count-1);
        return Ok(());
    }
    // No real network access from this fixture.
    let session = control_panel_abi::Session::open(strings, false)?;
    let mut icons = Vec::new();
    for app in &session.entries {
        let p = icon_paths
            .get(&(app.id.icon as u16))
            .ok_or("missing original icon")?;
        let icon = control_panel_resource::load_icon(p)?;
        println!(
            "CPL_ORIGINAL_APPL child={} icon={} dimensions={}x{} name={} help={}",
            app.id.data, app.id.icon, icon.width, icon.height, app.name, app.help_file
        );
        icons.push(icon);
    }
    let menu = State::new(read_menu(shell.join("messages/usa/CPL.RC"), "MMCPL")?);
    control_panel_x11::run(
        session,
        icons,
        &title,
        menu,
        &shell_defs,
        keyboard_id,
        a.get(2).map(Path::new),
        &control,
        mode == "--smoke",
    )
}
