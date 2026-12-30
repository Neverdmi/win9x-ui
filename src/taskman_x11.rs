//! Native X11 backend for the local original Taskman handler.
use crate::taskman_abi::{self as abi, Action, Host, Ids, Rect, Window};
use std::error::Error;
use win31_linux::{abi::Defines, dialog::Dialog, model::label};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{
            Atom, AtomEnum, ChangeGCAux, ClientMessageEvent, ConfigureWindowAux, ConnectionExt,
            CreateGCAux, CreateWindowAux, EventMask, Gcontext, InputFocus, MapState, PropMode,
            Rectangle, StackMode, WindowClass,
        },
        Event,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type Res<T> = Result<T, Box<dyn Error>>;
struct Atoms {
    clients: Atom,
    name: Atom,
    utf8: Atom,
    transient: Atom,
    active: Atom,
    protocols: Atom,
    delete: Atom,
    wm_check: Atom,
    wm_state: Atom,
    state: Atom,
    above: Atom,
}
fn atoms(c: &RustConnection) -> Res<Atoms> {
    let a = |s: &[u8]| -> Res<Atom> { Ok(c.intern_atom(false, s)?.reply()?.atom) };
    Ok(Atoms {
        clients: a(b"_NET_CLIENT_LIST")?,
        name: a(b"_NET_WM_NAME")?,
        utf8: a(b"UTF8_STRING")?,
        transient: a(b"WM_TRANSIENT_FOR")?,
        active: a(b"_NET_ACTIVE_WINDOW")?,
        protocols: a(b"WM_PROTOCOLS")?,
        delete: a(b"WM_DELETE_WINDOW")?,
        wm_check: a(b"_NET_SUPPORTING_WM_CHECK")?,
        wm_state: a(b"WM_STATE")?,
        state: a(b"_NET_WM_STATE")?,
        above: a(b"_NET_WM_STATE_ABOVE")?,
    })
}
fn property(
    c: &RustConnection,
    w: u32,
    a: Atom,
    kind: Atom,
) -> Option<x11rb::protocol::xproto::GetPropertyReply> {
    c.get_property(false, w, a, kind, 0, 2048)
        .ok()?
        .reply()
        .ok()
}
fn values(c: &RustConnection, w: u32, a: Atom, kind: Atom) -> Vec<u32> {
    property(c, w, a, kind)
        .and_then(|v| v.value32().map(|it| it.collect()))
        .unwrap_or_default()
}
fn text(c: &RustConnection, w: u32, a: &Atoms) -> String {
    let title = property(c, w, a.name, a.utf8)
        .filter(|v| v.format == 8 && !v.value.is_empty())
        .or_else(|| property(c, w, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()));
    title
        .map(|v| {
            String::from_utf8_lossy(&v.value)
                .trim_matches(char::from(0))
                .to_owned()
        })
        .unwrap_or_default()
}
fn collect(c: &RustConnection, root: u32, a: &Atoms, dialog: u32) -> Res<Vec<Window>> {
    let clients = values(c, root, a.clients, AtomEnum::WINDOW.into());
    let all = if clients.is_empty() {
        c.query_tree(root)?.reply()?.children
    } else {
        clients
    };
    let mut xids = Vec::new();
    for xid in all {
        if xid != dialog && !xids.contains(&xid) && xids.len() < 4096 {
            xids.push(xid);
        }
    }
    let mut windows = Vec::new();
    for (i, &xid) in xids.iter().enumerate() {
        let Ok(attrs) = c.get_window_attributes(xid)?.reply() else {
            continue;
        };
        if attrs.override_redirect {
            continue;
        }
        let owner = values(c, xid, a.transient, AtomEnum::WINDOW.into())
            .first()
            .map(|&o| {
                xids.iter()
                    .position(|&id| id == o)
                    .map(|j| j as u16 + 4)
                    .unwrap_or(3)
            })
            .unwrap_or(0);
        windows.push(Window {
            handle: i as u16 + 4,
            xid,
            title: text(c, xid, a),
            // Minimized managed clients are real tasks, unlike unmapped helper windows.
            visible: attrs.map_state == MapState::VIEWABLE
                || values(c, xid, a.wm_state, a.wm_state).first() == Some(&3),
            valid: true,
            owner,
            disabled: false,
        });
    }
    Ok(windows)
}
fn bounds(r: &win31_linux::dialog::DluRect) -> (i16, i16, u16, u16) {
    (
        r.x.saturating_mul(2),
        r.y.saturating_mul(2),
        r.w.saturating_mul(2),
        r.h.saturating_mul(2),
    )
}
fn control_bounds(
    d: &Dialog,
    control: &win31_linux::dialog::Control,
    size: (u16, u16),
) -> (i16, i16, u16, u16) {
    let (_, _, base_w, base_h) = bounds(&d.rect);
    let dx = size.0.saturating_sub(base_w);
    let dy = size.1.saturating_sub(base_h);
    let (x, y, w, h) = bounds(&control.rect);
    if control.class.eq_ignore_ascii_case("listbox") {
        (x, y, w.saturating_add(dx), h.saturating_add(dy))
    } else if control.class.eq_ignore_ascii_case("button") {
        // Keep the two rows at the bottom, distribute additional space over
        // the original three button columns; native size is pixel-identical.
        let col = if x < 100 {
            0
        } else if x < 200 {
            1
        } else {
            2
        };
        let extra = dx / 3;
        (
            x.saturating_add((extra * col) as i16),
            y.saturating_add(dy as i16),
            w.saturating_add(extra),
            h,
        )
    } else {
        (x, y.saturating_add(dy as i16), w.saturating_add(dx), h)
    }
}
fn inside(x: i16, y: i16, b: (i16, i16, u16, u16)) -> bool {
    i32::from(x) >= i32::from(b.0)
        && i32::from(y) >= i32::from(b.1)
        && i32::from(x) < i32::from(b.0) + i32::from(b.2)
        && i32::from(y) < i32::from(b.1) + i32::from(b.3)
}
struct Painter<'a> {
    c: &'a RustConnection,
    w: u32,
    gc: Gcontext,
    black: u32,
    white: u32,
    gray: u32,
    blue: u32,
}
impl Painter<'_> {
    fn fill(&self, b: (i16, i16, u16, u16), color: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: b.0,
                    y: b.1,
                    width: b.2,
                    height: b.3,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn frame(&self, b: (i16, i16, u16, u16)) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?
            .check()?;
        self.c
            .poly_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: b.0,
                    y: b.1,
                    width: b.2.saturating_sub(1),
                    height: b.3.saturating_sub(1),
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, fg: u32, bg: u32, max: usize) -> Res<()> {
        let bytes: Vec<_> = s
            .chars()
            .map(|ch| if ch.is_ascii() { ch as u8 } else { b'?' })
            .take(max.min(255))
            .collect();
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?
            .check()?;
        self.c.image_text8(self.w, self.gc, x, y, &bytes)?.check()?;
        Ok(())
    }
}
fn draw(p: &Painter<'_>, d: &Dialog, offset: usize, size: (u16, u16)) -> Res<()> {
    let (w, h) = size;
    p.fill((0, 0, w, h), p.gray)?;
    let (entries, selected) = abi::with(|s| (s.entries.clone(), s.selection));
    for control in &d.controls {
        let b = control_bounds(d, control, size);
        match control.class.to_ascii_lowercase().as_str() {
            "listbox" => {
                p.fill(b, p.white)?;
                p.frame(b)?;
                let n = (b.3.saturating_sub(4) / 16) as usize;
                for (line, e) in entries.iter().skip(offset).take(n).enumerate() {
                    let y = b.1 + 2 + line as i16 * 16;
                    let selected = selected == Some(line + offset);
                    let (fg, bg) = if selected {
                        (p.white, p.blue)
                    } else {
                        (p.black, p.white)
                    };
                    if selected {
                        p.fill((b.0 + 2, y, b.2.saturating_sub(4), 16), bg)?;
                    }
                    p.text(
                        b.0 + 4,
                        y + 12,
                        &e.text,
                        fg,
                        bg,
                        (b.2.saturating_sub(8) / 6) as usize,
                    )?;
                }
            }
            "button" => {
                p.fill(b, p.gray)?;
                p.frame(b)?;
                let s = label(&control.label);
                let tw = (s.chars().count() as i16 * 6).min(b.2 as i16 - 4);
                p.text(
                    b.0 + (b.2 as i16 - tw) / 2,
                    b.1 + b.3 as i16 / 2 + 4,
                    &s,
                    p.black,
                    p.gray,
                    (b.2.saturating_sub(4) / 6) as usize,
                )?;
            }
            "static" => {
                p.fill(b, p.black)?;
            }
            _ => {}
        }
    }
    p.c.flush()?;
    Ok(())
}
fn refresh(c: &RustConnection) {
    abi::with(|s| {
        for w in &mut s.windows {
            w.valid = c
                .get_window_attributes(w.xid)
                .ok()
                .and_then(|r| r.reply().ok())
                .is_some();
        }
    })
}
fn emit(c: &RustConnection, root: u32, a: &Atoms, allow_close: bool) -> Res<()> {
    let (actions, windows, screen) =
        abi::with(|h| (std::mem::take(&mut h.actions), h.windows.clone(), h.screen));
    let wm_check = !values(c, root, a.wm_check, AtomEnum::WINDOW.into()).is_empty();
    // The native WinUI WM publishes its managed client list and handles
    // _NET_ACTIVE_WINDOW even though it has no full EWMH check window yet.
    let managed_clients = values(c, root, a.clients, AtomEnum::WINDOW.into());
    for action in actions {
        println!("original taskman action: {action:?}");
        let lookup = |h| {
            windows
                .iter()
                .find(|v| v.valid && v.handle == h)
                .map(|v| v.xid)
        };
        match action {
            Action::Focus(h) => {
                if let Some(xid) = lookup(h) {
                    if wm_check || managed_clients.contains(&xid) {
                        let event = ClientMessageEvent::new(32, xid, a.active, [2, 0, 0, 0, 0]);
                        c.send_event(
                            false,
                            root,
                            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                            event,
                        )?
                        .check()?;
                    } else {
                        c.configure_window(
                            xid,
                            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                        )?
                        .check()?;
                        c.set_input_focus(InputFocus::PARENT, xid, x11rb::CURRENT_TIME)?
                            .check()?;
                    }
                }
            }
            Action::Close(h) => {
                // Never kill a process or destroy another client's window: only
                // the cooperative protocol, explicitly enabled by the operator.
                if !allow_close {
                    eprintln!("Task close request not sent (start with --allow-close).");
                    continue;
                }
                if let Some(xid) = lookup(h) {
                    if values(c, xid, a.protocols, AtomEnum::ATOM.into()).contains(&a.delete) {
                        let event =
                            ClientMessageEvent::new(32, xid, a.protocols, [a.delete, 0, 0, 0, 0]);
                        c.send_event(false, xid, EventMask::NO_EVENT, event)?
                            .check()?;
                    } else {
                        eprintln!("Client has no WM_DELETE_WINDOW protocol; no close sent.");
                    }
                }
            }
            Action::Cascade | Action::Tile { .. } => {
                let eligible: Vec<_> = windows
                    .iter()
                    .filter(|w| {
                        w.valid
                            && w.visible
                            && w.owner == 0
                            && !w.title.is_empty()
                            && c.get_window_attributes(w.xid)
                                .ok()
                                .and_then(|r| r.reply().ok())
                                .is_some_and(|attrs| attrs.map_state == MapState::VIEWABLE)
                    })
                    .collect();
                let n = eligible.len() as i32;
                if n == 0 {
                    continue;
                }
                for (i, w) in eligible.iter().enumerate() {
                    let i = i as i32;
                    let (x, y, ww, hh) = match action {
                        Action::Cascade => {
                            let delta = (i % 8) * 28;
                            (
                                delta,
                                delta,
                                (screen.0 * 3 / 4).max(50),
                                (screen.1 * 3 / 4).max(50),
                            )
                        }
                        Action::Tile { horizontal: true } => {
                            (0, i * (screen.1 / n), screen.0, (screen.1 / n - 4).max(40))
                        }
                        _ => (i * (screen.0 / n), 0, (screen.0 / n - 4).max(40), screen.1),
                    };
                    c.configure_window(
                        w.xid,
                        &ConfigureWindowAux::new()
                            .x(x)
                            .y(y)
                            .width(ww as u32)
                            .height(hh as u32),
                    )?
                    .check()?;
                }
            }
            Action::Beep => {
                c.bell(0)?.check()?;
            }
            Action::ArrangeIcons => {
                eprintln!("Minimized icon arrangement has no equivalent in this X11 backend.")
            }
        }
    }
    c.flush()?;
    Ok(())
}
fn fixture(c: &RustConnection, root: u32, a: &Atoms) -> Res<()> {
    // Synthetic windows exist only on the private smoke-test X server.
    for (idx, name) in ["Fixture A", "Fixture B", "Hidden fixture", "Owned fixture"]
        .iter()
        .enumerate()
    {
        let w = c.generate_id()?;
        c.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            w,
            root,
            20 + idx as i16 * 30,
            25,
            180,
            70,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )?
        .check()?;
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            name.as_bytes(),
        )?
        .check()?;
        if idx == 3 {
            c.change_property32(PropMode::REPLACE, w, a.transient, AtomEnum::WINDOW, &[root])?
                .check()?;
        }
        if idx != 2 {
            c.map_window(w)?.check()?;
        }
    }
    c.flush()?;
    Ok(())
}
pub fn run(dialog: Dialog, ids: Ids, defs: Defines, smoke: bool, allow_close: bool) -> Res<()> {
    let (c, screen_num) = x11rb::connect(None)?;
    let screen = &c.setup().roots[screen_num];
    let root = screen.root;
    let screen_size = (
        i32::from(screen.width_in_pixels),
        i32::from(screen.height_in_pixels),
    );
    let atoms = atoms(&c)?;
    if smoke {
        fixture(&c, root, &atoms)?;
    }
    let w = c.generate_id()?;
    let (_, _, width, height) = bounds(&dialog.rect);
    let gray = c
        .alloc_color(screen.default_colormap, 0xc000, 0xc000, 0xc000)?
        .reply()?
        .pixel;
    let blue = c
        .alloc_color(screen.default_colormap, 0, 0, 0x8000)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        w,
        root,
        0,
        0,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(gray).event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    c.change_property8(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        dialog.caption.as_bytes(),
    )?
    .check()?;
    c.change_property32(
        PropMode::REPLACE,
        w,
        atoms.protocols,
        AtomEnum::ATOM,
        &[atoms.delete],
    )?
    .check()?;
    let windows = collect(&c, root, &atoms, w)?;
    abi::start(Host::new(
        ids.clone(),
        windows,
        Rect {
            left: 0,
            top: 0,
            right: i32::from(width),
            bottom: i32::from(height),
        },
        screen_size,
    ));
    let (r, topmost) = abi::with(|h| (h.dialog, h.topmost));
    c.configure_window(w, &ConfigureWindowAux::new().x(r.left).y(r.top))?
        .check()?;
    if topmost {
        c.change_property32(
            PropMode::REPLACE,
            w,
            atoms.state,
            AtomEnum::ATOM,
            &[atoms.above],
        )?
        .check()?;
    }
    let font = c.generate_id()?;
    c.open_font(font, b"fixed")?.check()?;
    let gc = c.generate_id()?;
    c.create_gc(gc, w, &CreateGCAux::new().font(font))?
        .check()?;
    let normal = c.intern_atom(false, b"WM_NORMAL_HINTS")?.reply()?.atom;
    let kind = c.intern_atom(false, b"WM_SIZE_HINTS")?.reply()?.atom;
    let mut hints = [0u32; 18];
    hints[0] = (1 << 4) | (1 << 5);
    hints[5] = u32::from(width);
    hints[6] = u32::from(height);
    hints[7] = 4000;
    hints[8] = 4000;
    c.change_property32(PropMode::REPLACE, w, normal, kind, &hints)?
        .check()?;
    c.map_window(w)?.check()?;
    c.flush()?;
    let p = Painter {
        c: &c,
        w,
        gc,
        black: screen.black_pixel,
        white: screen.white_pixel,
        gray,
        blue,
    };
    let mut size = (width, height);
    draw(&p, &dialog, 0, size)?;
    if smoke {
        let names = abi::with(|h| h.entries.iter().map(|e| e.text.clone()).collect::<Vec<_>>());
        if !names.contains(&"Fixture A".to_owned())
            || !names.contains(&"Fixture B".to_owned())
            || names
                .iter()
                .any(|s| s == "Hidden fixture" || s == "Owned fixture")
        {
            return Err(format!("original filtering mismatch: {names:?}").into());
        }
        abi::with(|s| s.selection = s.entries.iter().position(|e| e.text == "Fixture B"));
        abi::dispatch(abi::WM_COMMAND, 1, 0);
        let (done, actions, want) = abi::with(|s| {
            (
                s.done,
                s.actions.clone(),
                s.entries[s.selection.unwrap()].window,
            )
        });
        if done != Some(false) || actions != vec![Action::Focus(want)] {
            return Err("original switch handler mismatch".into());
        }
        emit(&c, root, &atoms, false)?;
        let focus = c.get_input_focus()?.reply()?.focus;
        let xid = abi::with(|s| s.windows.iter().find(|w| w.handle == want).unwrap().xid);
        if focus != xid {
            return Err("native X11 focus mismatch".into());
        }
        println!("TASKMAN_X11_ORIGINAL_PASS entries={names:?} focused_xid={focus}");
        return Ok(());
    }
    let mut offset = 0usize;
    let mut last: Option<(usize, u32)> = None;
    let list = dialog
        .controls
        .iter()
        .find(|q| q.class.eq_ignore_ascii_case("listbox"))
        .ok_or("task list control absent")?;
    let mut lb = control_bounds(&dialog, list, size);
    let mut rows = (lb.3.saturating_sub(4) / 16).max(1) as usize;
    loop {
        let event = c.wait_for_event()?;
        match event {
            Event::Expose(e) if e.window == w => draw(&p, &dialog, offset, size)?,
            Event::ConfigureNotify(e) if e.window == w => {
                size = (e.width.max(width), e.height.max(height));
                lb = control_bounds(&dialog, list, size);
                rows = (lb.3.saturating_sub(4) / 16).max(1) as usize;
                let (count, selection) = abi::with(|h| (h.entries.len(), h.selection));
                offset = offset.min(count.saturating_sub(rows));
                if let Some(i) = selection {
                    if i < offset {
                        offset = i;
                    } else if i >= offset + rows {
                        offset = i + 1 - rows;
                    }
                }
                last = None;
                draw(&p, &dialog, offset, size)?;
            }
            Event::ButtonPress(e) if e.event == w => {
                refresh(&c);
                abi::with(|h| {
                    h.shift = e.state.contains(x11rb::protocol::xproto::KeyButMask::SHIFT)
                });
                if inside(e.event_x, e.event_y, lb) {
                    let n = abi::with(|h| h.entries.len());
                    if e.detail == 4 {
                        offset = offset.saturating_sub(1);
                    } else if e.detail == 5 {
                        offset = (offset + 1).min(n.saturating_sub(rows));
                    } else if e.detail == 1 {
                        let idx = offset + (e.event_y - lb.1 - 2).max(0) as usize / 16;
                        if idx < n {
                            abi::with(|h| h.selection = Some(idx));
                            if last.is_some_and(|(i, t)| i == idx && e.time.wrapping_sub(t) < 400) {
                                abi::dispatch(abi::WM_COMMAND, ids.list, abi::DOUBLE_CLICK);
                            }
                            last = Some((idx, e.time));
                        }
                    }
                } else if e.detail == 1 {
                    if let Some(button) = dialog.controls.iter().find(|q| {
                        q.class.eq_ignore_ascii_case("button")
                            && inside(e.event_x, e.event_y, control_bounds(&dialog, q, size))
                    }) {
                        let id = defs.resolve(&button.id).ok_or("unknown resource command")?;
                        abi::dispatch(abi::WM_COMMAND, id, 0);
                    }
                }
                draw(&p, &dialog, offset, size)?;
            }
            Event::KeyPress(e) if e.event == w => {
                let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                let k = keys.first().copied().unwrap_or(0);
                if k == 0xff0d || k == 0xff1b {
                    refresh(&c);
                    abi::dispatch(abi::WM_COMMAND, if k == 0xff0d { 1 } else { 2 }, 0);
                } else if k == 0xff52 || k == 0xff54 {
                    abi::with(|s| {
                        if !s.entries.is_empty() {
                            let i = s.selection.unwrap_or(0);
                            let i = if k == 0xff52 {
                                i.saturating_sub(1)
                            } else {
                                (i + 1).min(s.entries.len() - 1)
                            };
                            s.selection = Some(i);
                            if i < offset {
                                offset = i;
                            } else if i >= offset + rows {
                                offset = i + 1 - rows;
                            }
                        }
                    });
                    draw(&p, &dialog, offset, size)?;
                }
            }
            // The native Task Manager remains available while interacting with
            // another application. Original Switch/Cancel/Tiling commands
            // still dismiss it, but shell focus changes never synthesize
            // the Win16 transient-dialog WM_ACTIVATEAPP cancellation.
            Event::ClientMessage(e)
                if e.window == w
                    && e.type_ == atoms.protocols
                    && e.data.as_data32()[0] == atoms.delete =>
            {
                abi::dispatch(abi::WM_COMMAND, 2, 0);
            }
            _ => {}
        }
        abi::drain_posted();
        if abi::with(|s| s.done.is_some() || s.hidden) {
            c.unmap_window(w)?.check()?;
            c.flush()?;
            emit(&c, root, &atoms, allow_close)?;
            break;
        }
        emit(&c, root, &atoms, allow_close)?;
    }
    Ok(())
}
