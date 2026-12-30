//! Minimal native X11 host window management. No Windows code or assets.
//! This is a development session backend, not the complete Win16 USER shell.
use std::{
    error::Error,
    io::{self, Write},
};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::*;
use x11rb::protocol::{ErrorKind, Event};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::CURRENT_TIME;

type R<T> = Result<T, Box<dyn Error>>;
struct Host {
    conn: RustConnection,
    root: Window,
    clients: Vec<Window>,
    active: Option<Window>,
    client_list: Atom,
    active_window: Atom,
    wm_state: Atom,
}
fn tolerate(result: Result<(), ReplyError>) -> R<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => Ok(false),
        Err(e) => Err(Box::new(e)),
    }
}
impl Host {
    fn connect(display: &str) -> R<Self> {
        // An explicit local development display is mandatory. Never silently
        // claim the user's normal desktop or displace another manager.
        if !display.starts_with(':')
            || display.len() > 20
            || !display[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Err("specify an explicit local X11 display such as :99".into());
        }
        let (conn, n) = RustConnection::connect(Some(display))?;
        let root = conn.setup().roots[n].root;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY),
        )?
        .check()
        .map_err(|e| format!("cannot claim X11 root (another window manager may own it): {e}"))?;
        let client_list = conn.intern_atom(false, b"_NET_CLIENT_LIST")?.reply()?.atom;
        let active_window = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        let wm_state = conn.intern_atom(false, b"WM_STATE")?.reply()?.atom;
        let mut host = Self {
            conn,
            root,
            clients: Vec::new(),
            active: None,
            client_list,
            active_window,
            wm_state,
        };
        let windows = host.conn.query_tree(root)?.reply()?.children;
        for w in windows {
            let a = match host.conn.get_window_attributes(w)?.reply() {
                Ok(a) => a,
                Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => continue,
                Err(e) => return Err(e.into()),
            };
            if !a.override_redirect
                && a.class == WindowClass::INPUT_OUTPUT
                && a.map_state == MapState::VIEWABLE
            {
                host.adopt(w)?;
            }
        }
        host.publish()?;
        Ok(host)
    }
    fn publish(&self) -> R<()> {
        self.conn
            .change_property32(
                PropMode::REPLACE,
                self.root,
                self.client_list,
                AtomEnum::WINDOW,
                &self.clients,
            )?
            .check()?;
        self.conn
            .change_property32(
                PropMode::REPLACE,
                self.root,
                self.active_window,
                AtomEnum::WINDOW,
                &[self.active.unwrap_or(0)],
            )?
            .check()?;
        self.conn.flush()?;
        Ok(())
    }
    fn adopt(&mut self, w: Window) -> R<()> {
        if self.clients.contains(&w) {
            return Ok(());
        }
        match self
            .conn
            .grab_button(
                false,
                w,
                EventMask::BUTTON_PRESS,
                GrabMode::SYNC,
                GrabMode::ASYNC,
                0u32,
                0u32,
                ButtonIndex::ANY,
                ModMask::ANY,
            )?
            .check()
        {
            Ok(()) => {}
            Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Access => {
                eprintln!("client {w}: click-to-focus grab conflicts with app grab");
            }
            Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => return Ok(()),
            Err(e) => return Err(e.into()),
        }
        if !tolerate(
            self.conn
                .change_property32(PropMode::REPLACE, w, self.wm_state, self.wm_state, &[1, 0])?
                .check(),
        )? {
            return Ok(());
        }
        self.clients.push(w);
        self.publish()
    }
    fn focus(&mut self, w: Window) -> R<()> {
        if !self.clients.contains(&w) || self.active == Some(w) {
            return Ok(());
        }
        // A client can withdraw between MapRequest and focus. Treat the
        // corresponding BadWindow/BadMatch as a benign X11 lifetime race.
        match self
            .conn
            .set_input_focus(InputFocus::PARENT, w, CURRENT_TIME)?
            .check()
        {
            Ok(()) => {
                self.active = Some(w);
                self.publish()?;
            }
            Err(ReplyError::X11Error(e))
                if e.error_kind == ErrorKind::Window || e.error_kind == ErrorKind::Match => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
    fn remove(&mut self, w: Window, withdraw: bool) -> R<()> {
        if let Some(i) = self.clients.iter().position(|v| *v == w) {
            self.clients.remove(i);
            if withdraw {
                tolerate(
                    self.conn
                        .ungrab_button(ButtonIndex::ANY, w, ModMask::ANY)?
                        .check(),
                )?;
                tolerate(self.conn.delete_property(w, self.wm_state)?.check())?;
            }
            if self.active == Some(w) {
                self.active = None;
                if let Some(&last) = self.clients.last() {
                    self.focus(last)?;
                }
            }
            self.publish()?;
        }
        Ok(())
    }
    fn run(mut self) -> R<()> {
        println!("NATIVE_X11_HOST_WM_READY clients={}", self.clients.len());
        io::stdout().flush()?;
        loop {
            match self.conn.wait_for_event()? {
                Event::MapRequest(e) if e.parent == self.root => {
                    let a = match self.conn.get_window_attributes(e.window)?.reply() {
                        Ok(a) => a,
                        Err(ReplyError::X11Error(err)) if err.error_kind == ErrorKind::Window => {
                            continue
                        }
                        Err(err) => return Err(err.into()),
                    };
                    if !a.override_redirect && a.class == WindowClass::INPUT_OUTPUT {
                        self.adopt(e.window)?;
                    }
                    if tolerate(self.conn.map_window(e.window)?.check())? {
                        self.focus(e.window)?;
                    }
                }
                Event::ConfigureRequest(e) if e.parent == self.root => {
                    tolerate(
                        self.conn
                            .configure_window(
                                e.window,
                                &ConfigureWindowAux::from_configure_request(&e),
                            )?
                            .check(),
                    )?;
                }
                Event::ButtonPress(e) if self.clients.contains(&e.event) => {
                    let result = self
                        .conn
                        .configure_window(
                            e.event,
                            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                        )?
                        .check();
                    let focus = tolerate(result).and_then(|_| self.focus(e.event));
                    self.conn
                        .allow_events(Allow::REPLAY_POINTER, e.time)?
                        .check()?;
                    focus?;
                }
                Event::UnmapNotify(e) if e.event == self.root => self.remove(e.window, true)?,
                Event::DestroyNotify(e) if e.event == self.root => self.remove(e.window, false)?,
                Event::ClientMessage(e) if e.type_ == self.active_window && e.format == 32 => {
                    if self.clients.contains(&e.window) {
                        tolerate(
                            self.conn
                                .configure_window(
                                    e.window,
                                    &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                                )?
                                .check(),
                        )?;
                        self.focus(e.window)?;
                    }
                }
                _ => {}
            }
            self.conn.flush()?;
        }
    }
}
fn main() -> R<()> {
    let arg: Vec<_> = std::env::args().skip(1).collect();
    if arg.len() != 2 || arg[0] != "--display" {
        return Err("usage: win31-host-wm --display :N (private test session only)".into());
    }
    Host::connect(&arg[1])?.run()
}
