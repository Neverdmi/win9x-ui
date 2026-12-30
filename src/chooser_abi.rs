#![allow(non_snake_case, non_upper_case_globals)]
// Optional local adapter for a separately provided, authorized C object.
// Public code implements only a small host-side Win16 API boundary.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;

use crate::abi::Defines;

const WM_INITDIALOG: u16 = 0x0110;
const WM_COMMAND: u16 = 0x0111;
const HELP_MESSAGE: u16 = 0xc123;
const IDOK: u16 = 1;
const IDCANCEL: u16 = 2;

#[derive(Clone, Copy, Debug)]
pub struct ChooserIds {
    pub group: u16,
    pub item: u16,
    pub help: u16,
    pub type_group: u16,
    pub type_item: u16,
}
impl ChooserIds {
    pub fn from_headers(progman: &Defines, dialog: &Defines) -> Option<Self> {
        Some(Self {
            group: dialog.resolve("IDD_GROUP")?,
            item: dialog.resolve("IDD_ITEM")?,
            help: dialog.resolve("IDD_HELP")?,
            type_group: progman.resolve("TYPE_GROUP")?,
            type_item: progman.resolve("TYPE_ITEM")?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub selection: u16,
    pub checked: Option<u16>,
    pub group_enabled: bool,
    pub item_enabled: bool,
    pub dialog_result: Option<bool>,
    pub help_count: u32,
}

struct Host {
    ids: ChooserIds,
    selection: u16,
    group_ok: bool,
    enabled: BTreeMap<u16, bool>,
    checked: Option<u16>,
    result: Option<bool>,
    help: u32,
}
static SERIAL: Mutex<()> = Mutex::new(());
static HOST: Mutex<Option<Host>> = Mutex::new(None);

// C-facing symbols used by the independently compiled original procedure.
// SERIAL protects a single adapter instance; no foreign thread may call it.
#[no_mangle]
pub static mut wNewSelection: u16 = 0;
#[no_mangle]
pub static mut wEditLevel: u16 = 0;
#[no_mangle]
pub static mut wHelpMessage: u16 = HELP_MESSAGE;
#[no_mangle]
pub static mut pCurrentGroup: *mut c_void = std::ptr::null_mut();

#[no_mangle]
pub extern "C" fn SelectionType() -> u16 {
    HOST.lock().unwrap().as_ref().unwrap().selection
}
#[no_mangle]
pub extern "C" fn GroupCheck(_: *mut c_void) -> i32 {
    i32::from(HOST.lock().unwrap().as_ref().unwrap().group_ok)
}
#[no_mangle]
pub extern "C" fn GetDlgItem(_: u16, id: u16) -> u16 {
    id
}
#[no_mangle]
pub extern "C" fn EnableWindow(id: u16, enable: i32) -> i32 {
    let mut lock = HOST.lock().unwrap();
    let h = lock.as_mut().unwrap();
    i32::from(h.enabled.insert(id, enable != 0).unwrap_or(true))
}
#[no_mangle]
pub extern "C" fn IsWindowEnabled(id: u16) -> i32 {
    i32::from(
        *HOST
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .enabled
            .get(&id)
            .unwrap_or(&true),
    )
}
#[no_mangle]
pub extern "C" fn CheckRadioButton(_: u16, _: u16, _: u16, id: u16) -> i32 {
    HOST.lock().unwrap().as_mut().unwrap().checked = Some(id);
    1
}
#[no_mangle]
pub extern "C" fn EndDialog(_: u16, result: i32) -> i32 {
    HOST.lock().unwrap().as_mut().unwrap().result = Some(result != 0);
    1
}
#[no_mangle]
pub extern "C" fn PMHelp(_: u16) {
    HOST.lock().unwrap().as_mut().unwrap().help += 1;
}

extern "C" {
    fn ChooserDlgProc(hdlg: u16, msg: u16, wparam: u16, lparam: i32) -> i32;
}

fn snap() -> Snapshot {
    let lock = HOST.lock().unwrap();
    let h = lock.as_ref().unwrap();
    Snapshot {
        selection: unsafe { wNewSelection },
        checked: h.checked,
        group_enabled: *h.enabled.get(&h.ids.group).unwrap_or(&true),
        item_enabled: *h.enabled.get(&h.ids.item).unwrap_or(&true),
        dialog_result: h.result,
        help_count: h.help,
    }
}
/// A local run of the original compiled handler with a synthetic host state.
/// This exercises its actual control-flow, without executing Windows programs.
pub fn exercise(
    ids: ChooserIds,
    initial: u16,
    group_ok: bool,
    edit_level: u16,
    commands: &[u16],
) -> Vec<Snapshot> {
    let _serial = SERIAL.lock().unwrap();
    *HOST.lock().unwrap() = Some(Host {
        ids,
        selection: initial,
        group_ok,
        enabled: BTreeMap::new(),
        checked: None,
        result: None,
        help: 0,
    });
    unsafe {
        wNewSelection = initial;
        wEditLevel = edit_level;
        wHelpMessage = HELP_MESSAGE;
    }
    unsafe {
        ChooserDlgProc(1, WM_INITDIALOG, 0, 0);
    }
    let mut out = vec![snap()];
    for &command in commands {
        {
            let mut lock = HOST.lock().unwrap();
            let h = lock.as_mut().unwrap();
            // Host-side automatic radio behavior. Disabled controls remain
            // disabled even when deliberately injecting a command for a test.
            if (command == ids.group || command == ids.item)
                && *h.enabled.get(&command).unwrap_or(&true)
            {
                h.checked = Some(command);
            }
        }
        unsafe {
            ChooserDlgProc(1, WM_COMMAND, command, 0);
        }
        out.push(snap());
        if out.last().unwrap().dialog_result.is_some() {
            break;
        }
    }
    *HOST.lock().unwrap() = None;
    out
}
pub fn proof(ids: ChooserIds) -> Result<(), String> {
    let a = exercise(ids, ids.type_item, true, 0, &[ids.group, IDOK]);
    if a.len() != 3
        || a[0].checked != Some(ids.item)
        || a[1].selection != ids.type_group
        || a[2].dialog_result != Some(true)
    {
        return Err(format!("normal scenario: {a:?}"));
    }
    let b = exercise(ids, ids.type_item, false, 0, &[ids.item, IDCANCEL]);
    if b.len() != 3
        || b[0].item_enabled
        || b[0].selection != ids.type_group
        || b[1].selection != ids.type_group
        || b[2].dialog_result != Some(false)
    {
        return Err(format!("readonly group scenario: {b:?}"));
    }
    let c = exercise(ids, ids.type_group, true, 1, &[ids.group, ids.help, IDOK]);
    if c.len() != 4
        || c[0].group_enabled
        || c[0].selection != ids.type_item
        || c[1].selection != ids.type_item
        || c[2].help_count != 1
        || c[3].dialog_result != Some(true)
    {
        return Err(format!("edit restriction scenario: {c:?}"));
    }
    Ok(())
}
