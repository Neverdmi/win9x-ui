use crate::abi::Defines;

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
