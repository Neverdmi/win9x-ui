#[path = "../taskman_abi.rs"]
mod taskman_abi;
#[path = "../taskman_x11.rs"]
mod taskman_x11;

use std::error::Error;
use taskman_abi::{Action, Host, Ids, Rect, Window};
use win31_linux::{abi::Defines, dialog::read_dialog};

fn proof(ids: Ids, case: &str) -> Result<(), Box<dyn Error>> {
    let win = |h, title: &str, owner, visible, valid, disabled| Window {
        handle: h,
        xid: h as u32,
        title: title.into(),
        owner,
        visible,
        valid,
        disabled,
    };
    let mut windows = vec![
        win(4, "Alpha", 0, true, true, false),
        win(5, "Beta", 0, true, true, false),
        win(6, "Owned", 4, true, true, false),
        win(7, "Hidden", 0, false, true, false),
        win(8, "", 0, true, true, false),
    ];
    if case == "disabled" {
        windows[0].disabled = true;
    }
    taskman_abi::start(Host::new(
        ids.clone(),
        windows,
        Rect {
            left: 0,
            top: 0,
            right: 320,
            bottom: 214,
        },
        (800, 600),
    ));
    let valid = taskman_abi::with(|s| {
        s.entries.iter().map(|e| e.window).collect::<Vec<_>>() == vec![4, 5]
            && s.selection == Some(0)
            && s.dialog.left == 240
            && s.dialog.top == 193
            && s.topmost
    });
    if !valid {
        return Err("original initialization mismatch".into());
    }
    if case == "stale" {
        taskman_abi::with(|s| s.windows[0].valid = false);
    }
    if case == "horizontal" {
        taskman_abi::with(|s| s.shift = true);
    }
    let (command, lp, want, done) = match case {
        "switch" => (1, 0, vec![Action::Focus(6)], false),
        "double" => (
            ids.list,
            taskman_abi::DOUBLE_CLICK,
            vec![Action::Focus(6)],
            false,
        ),
        "cancel" => (2, 0, vec![], false),
        "end" => (ids.end, 0, vec![Action::Focus(6), Action::Close(4)], true),
        "disabled" => (ids.end, 0, vec![Action::Beep, Action::Focus(6)], false),
        "stale" => (ids.end, 0, vec![Action::Beep], false),
        "tile" => (ids.tile, 0, vec![Action::Tile { horizontal: false }], true),
        "horizontal" => (ids.tile, 0, vec![Action::Tile { horizontal: true }], true),
        "cascade" => (ids.cascade, 0, vec![Action::Cascade], true),
        "icons" => (ids.icons, 0, vec![Action::ArrangeIcons], true),
        "deactivate" => (0, 0, vec![], false),
        _ => return Err("unrecognized proof case".into()),
    };
    if case == "deactivate" {
        taskman_abi::dispatch(taskman_abi::WM_ACTIVATEAPP, 0, 0);
        taskman_abi::drain_posted();
    } else {
        taskman_abi::dispatch(taskman_abi::WM_COMMAND, command, lp);
    }
    let (actions, result) = taskman_abi::with(|s| (s.actions.clone(), s.done));
    if actions != want || result != Some(done) {
        return Err(format!("case {case} mismatch: {actions:?} {result:?}").into());
    }
    println!("TASKMAN_ORIGINAL_HANDLER_PASS {case}: {actions:?}");
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err(
            "usage: taskman-native TASKMAN.H TASKMAN.RC [--smoke|--proof CASE|--allow-close]"
                .into(),
        );
    }
    let defs = Defines::read(&args[0])?;
    let ids = Ids::read(&defs).ok_or("taskman control ID missing")?;
    if args.len() == 4 && args[2] == "--proof" {
        return proof(ids, &args[3]);
    }
    let smoke = args.len() == 3 && args[2] == "--smoke";
    let allow_close = args.len() == 3 && args[2] == "--allow-close";
    if args.len() != 2 && !smoke && !allow_close {
        return Err("invalid options".into());
    }
    let dialog = read_dialog(&args[1], "TASKMANDLG")?;
    taskman_x11::run(dialog, ids, defs, smoke, allow_close)
}
