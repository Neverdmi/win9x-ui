//! Native Rust state transitions for the resource-defined New Item dialog.
pub use win31_linux::chooser_types::{ChooserIds, Snapshot};
const IDOK: u16 = 1;
const IDCANCEL: u16 = 2;

pub fn exercise(
    ids: ChooserIds,
    initial: u16,
    group_ok: bool,
    edit_level: u16,
    commands: &[u16],
) -> Vec<Snapshot> {
    let group_enabled = edit_level == 0;
    let item_enabled = group_ok;
    let checked = if initial == ids.type_item && item_enabled {
        Some(ids.item)
    } else if group_enabled {
        Some(ids.group)
    } else if item_enabled {
        Some(ids.item)
    } else {
        None
    };
    let mut state = Snapshot {
        selection: if checked == Some(ids.item) {
            ids.type_item
        } else if checked == Some(ids.group) {
            ids.type_group
        } else {
            initial
        },
        checked,
        group_enabled,
        item_enabled,
        dialog_result: None,
        help_count: 0,
    };
    let mut result = vec![state.clone()];
    for &command in commands {
        if command == ids.group && state.group_enabled {
            state.selection = ids.type_group;
            state.checked = Some(ids.group);
        } else if command == ids.item && state.item_enabled {
            state.selection = ids.type_item;
            state.checked = Some(ids.item);
        } else if command == ids.help {
            state.help_count = state.help_count.saturating_add(1);
        } else if command == IDOK && state.checked.is_some() {
            state.dialog_result = Some(true);
        } else if command == IDCANCEL {
            state.dialog_result = Some(false);
        }
        result.push(state.clone());
        if state.dialog_result.is_some() {
            break;
        }
    }
    result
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
