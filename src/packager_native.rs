use x11rb::protocol::xproto::ConnectionExt;
// Local, inert Packager metadata editor. No command execution or OLE activation.
#[path = "resize_menu_min.rs"]
mod resize_menu_min;
#[path = "packager_ui.rs"]
mod ui;
use std::path::Path;
use ui::{bounds, control_id, draw_dialog, validate_dialog, Edit, Window, R};
use win31_linux::{
    abi::Defines,
    dialog::read_dialog,
    model::{Action, Rect, State},
    resource::read_menu,
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::KeyButMask, Event},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Label,
    Command,
}
#[derive(Clone, Copy)]
struct Ids {
    icon: u16,
    command: u16,
}
impl Ids {
    fn read(src: &Path) -> R<Self> {
        let d = Defines::read(src.join("OLERC.H"))?;
        let get = |n: &str| -> R<u16> { d.resolve(n).ok_or_else(|| format!("missing {n}").into()) };
        Ok(Self {
            icon: get("IDD_ICONTEXT")?,
            command: get("IDD_COMMAND")?,
        })
    }
    fn field(self, k: Kind) -> u16 {
        if k == Kind::Label {
            self.icon
        } else {
            self.command
        }
    }
}
#[derive(Clone)]
struct Host {
    kind: Kind,
    edit: Edit,
    done: Option<i32>,
    committed: String,
}
impl Host {
    fn init(kind: Kind, ids: Ids, text: &str) -> R<Self> {
        let limit = match kind {
            Kind::Label => 39,
            Kind::Command => 499,
        };
        if ids.field(kind) == 0
            || !text.is_ascii()
            || text.as_bytes().contains(&0)
            || text.len() > limit
        {
            return Err("metadata outside edit bounds".into());
        }
        Ok(Self {
            kind,
            edit: Edit {
                text: text.to_owned(),
                limit,
                selected_all: true,
                checked: false,
                enabled: true,
            },
            done: None,
            committed: text.to_owned(),
        })
    }
    fn call(&mut self, msg: u32, wp: u16) -> R<()> {
        if msg != 0x111 || self.done.is_some() {
            return Err("invalid dialog event".into());
        }
        match wp {
            1 => {
                let max = match self.kind {
                    Kind::Label => 39,
                    Kind::Command => 79,
                };
                self.committed = self.edit.text.chars().take(max).collect();
                self.done = Some(if self.kind == Kind::Label { 0 } else { 1 });
            }
            2 => self.done = Some(if self.kind == Kind::Label { 1 } else { 0 }),
            // Other dialog controls do not commit metadata.
            _ => {}
        }
        Ok(())
    }
    fn accepted(&self) -> bool {
        self.done == Some(if self.kind == Kind::Label { 0 } else { 1 })
    }
    fn value(&self) -> String {
        self.committed.clone()
    }
}
fn native_command(text: &str) -> R<Vec<u8>> {
    if !text.is_ascii() || text.as_bytes().contains(&0) || text.len() > 499 {
        return Err("invalid inert command text".into());
    }
    // Legacy-compatible inert format: a little-endian false link flag,
    // followed by ASCII metadata and its NUL terminator. No execution.
    let mut bytes = Vec::with_capacity(text.len() + 3);
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    Ok(bytes)
}
fn proof(ids: Ids) -> R<()> {
    let mut label = Host::init(Kind::Label, ids, "before")?;
    if label.edit.limit != 39 || !label.edit.selected_all {
        return Err("label initial state mismatch".into());
    }
    label.edit.key(b'X' as u32, false);
    label.call(0x111, 1)?;
    if !label.accepted() || label.value() != "X" {
        return Err("original label apply mismatch".into());
    }
    let mut cancel = Host::init(Kind::Label, ids, "keep")?;
    cancel.edit.text = "discard".into();
    cancel.call(0x111, 2)?;
    if cancel.accepted() || cancel.value() != "keep" {
        return Err("original label cancel mismatch".into());
    }
    let mut command = Host::init(Kind::Command, ids, "inert")?;
    if command.edit.limit != 499 {
        return Err("command limit mismatch".into());
    }
    command.edit.text = "q".repeat(100);
    command.call(0x111, 1)?;
    if !command.accepted() || command.value().len() != 79 {
        return Err("original command bounded-copy mismatch".into());
    }
    assert_eq!(
        native_command(&command.value())?,
        [vec![0, 0], vec![b'q'; 79], vec![0]].concat()
    );
    let mut cancel = Host::init(Kind::Command, ids, "keep")?;
    cancel.edit.text = "discard".into();
    cancel.call(0x111, 2)?;
    if cancel.accepted() || cancel.value() != "keep" {
        return Err("original command cancel mismatch".into());
    }
    println!("PACKAGER_ORIGINAL_PROOF_OK label/cmd init apply cancel, original 79 byte copy and serializer");
    Ok(())
}
fn dialog(src: &Path, parent: u32, ids: Ids, k: Kind, previous: &str) -> R<Option<String>> {
    let rc = src.join("messages/usa/PACKAGER.RC");
    let defs = Defines::read(src.join("OLERC.H"))?;
    let d = read_dialog(
        rc,
        if k == Kind::Label {
            "DTCHANGETEXT"
        } else {
            "DTCHANGECMDTEXT"
        },
    )?;
    validate_dialog(&d)?;
    let w = Window::new(&d.caption, (d.rect.w * 2, d.rect.h * 2), Some(parent))?;
    let mut h = Host::init(k, ids, previous)?;
    draw_dialog(&w, &d, &defs, &h.edit, |_| true)?;
    println!("PACKAGER_DIALOG_OPEN {k:?}");
    while h.done.is_none() {
        match w.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => {}
            Event::KeyPress(e) => {
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let key = w.keysym(e.detail, e.state.contains(KeyButMask::SHIFT))?;
                if key == 0xff0d {
                    h.call(0x111, 1)?;
                } else if key == 0xff1b {
                    h.call(0x111, 2)?;
                } else {
                    h.edit.key(key, ctrl);
                }
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(c) = d
                    .controls
                    .iter()
                    .find(|c| bounds(&c.rect).contains(e.event_x, e.event_y))
                {
                    if c.class.eq_ignore_ascii_case("edit") {
                        h.edit.selected_all = false;
                    } else {
                        let id = control_id(c, &defs)?;
                        h.call(0x111, id)?;
                    }
                }
            }
            Event::ClientMessage(e) if w.is_close(&e) => h.call(0x111, 2)?,
            Event::DestroyNotify(e) if e.window == w.xid => {
                h.call(0x111, 2)?;
                break;
            }
            _ => {}
        }
        if h.done.is_none() {
            draw_dialog(&w, &d, &defs, &h.edit, |_| true)?;
        }
    }
    let value = h.accepted().then(|| h.value());
    println!(
        "PACKAGER_DIALOG_{:?}_{}",
        k,
        if value.is_some() { "APPLY" } else { "CANCEL" }
    );
    Ok(value)
}
fn gui(src: &Path, ids: Ids, smoke: bool) -> R<()> {
    let mut menu = State::new(read_menu(
        src.join("messages/usa/PACKAGER.RC"),
        "ID_APPLICATION",
    )?);
    let mut label = String::from("Scratch package");
    let mut command = String::from("inert preview");
    let min = resize_menu_min::minimum_with_menus(&menu, (330, 180));
    let mut w = Window::new_with_minimum(
        "Object Packager - inert local metadata",
        (640u16.max(min.0), 360u16.max(min.1)),
        None,
        Some(min),
    )?;
    loop {
        w.clear()?;
        let width = w.w;
        let half = width / 2;
        for (x, title, text) in [
            (4, "Appearance", label.as_str()),
            (half as i16 + 4, "Content", command.as_str()),
        ] {
            w.fill(
                Rect {
                    x,
                    y: 30,
                    w: half.saturating_sub(8),
                    h: w.h.saturating_sub(64),
                },
                w.white,
            )?;
            w.frame(
                Rect {
                    x,
                    y: 30,
                    w: half.saturating_sub(8),
                    h: w.h.saturating_sub(64),
                },
                w.ink,
            )?;
            w.text(x + 8, 48, title, w.ink, 40)?;
            let cols = usize::from(half.saturating_sub(24) / 6).max(1);
            let rows = usize::from(w.h.saturating_sub(110) / 16).max(1);
            for (row, chunk) in text.as_bytes().chunks(cols).take(rows).enumerate() {
                w.text(
                    x + 8,
                    74 + row as i16 * 16,
                    &String::from_utf8_lossy(chunk),
                    w.ink,
                    cols,
                )?;
            }
        }
        let bytes = native_command(&command)?;
        w.text(
            8,
            w.h.saturating_sub(21) as i16,
            &format!("Inert command data: {} bytes.", bytes.len()),
            w.ink,
            95,
        )?;
        w.text(
            8,
            w.h.saturating_sub(6) as i16,
            "No execution or external objects.",
            w.ink,
            95,
        )?;
        w.menu(&menu)?;
        if smoke {
            w.conn.get_geometry(w.xid)?.reply()?;
            println!("PACKAGER_X11_SMOKE_OK");
            break;
        }
        match w.conn.wait_for_event()? {
            Event::ConfigureNotify(e) if e.window == w.xid => {
                w.w = e.width;
                w.h = e.height;
            }
            Event::ButtonPress(e) if e.detail == 1 => match menu.click(e.event_x, e.event_y) {
                Action::Command(c) => match c.as_str() {
                    "IDM_LABEL" => {
                        if let Some(v) = dialog(src, w.xid, ids, Kind::Label, &label)? {
                            label = v;
                            println!("PACKAGER_LABEL {label}");
                        }
                    }
                    "IDM_COMMAND" => {
                        if let Some(v) = dialog(src, w.xid, ids, Kind::Command, &command)? {
                            command = v;
                            println!(
                                "PACKAGER_COMMAND_INERT {} bytes",
                                native_command(&command)?.len()
                            );
                        }
                    }
                    "IDM_NEW" => {
                        label.clear();
                        command.clear();
                    }
                    "IDM_EXIT" => break,
                    _ => println!("PACKAGER_UNPORTED_COMMAND {c}"),
                },
                _ => {}
            },
            Event::ClientMessage(e) if w.is_close(&e) => break,
            Event::KeyPress(e) if w.keysym(e.detail, false)? == 0xff1b => {
                if menu.is_open() {
                    menu.close();
                } else {
                    break;
                }
            }
            Event::DestroyNotify(e) if e.window == w.xid => break,
            _ => {}
        }
    }
    Ok(())
}
pub fn run() -> R<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args.len() > 2 {
        return Err("usage: packager-native SOURCE [--proof|--smoke]".into());
    }
    let src = Path::new(&args[0]);
    let ids = Ids::read(src)?;
    proof(ids)?;
    match args.get(1).map(String::as_str) {
        Some("--proof") => Ok(()),
        Some("--smoke") => gui(src, ids, true),
        None => gui(src, ids, false),
        _ => Err("invalid argument".into()),
    }
}
