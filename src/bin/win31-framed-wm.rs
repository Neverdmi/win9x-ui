//! Private X11 session host that draws the original USER non-client frame.
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    io::{self, Write},
};
use win31_linux::win16_frame::{original, CaptionGlyph, CaptionStyle, FrameRect, FrameTheme};
use x11rb::{
    connection::Connection,
    errors::ReplyError,
    protocol::{xproto::*, ErrorKind, Event},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
};
type R<T> = Result<T, Box<dyn Error>>;
#[derive(Clone, Copy)]
struct Managed {
    client: u32,
    frame: u32,
    x: i32,
    y: i32,
    w: u16,
    h: u16,
}
struct Atoms {
    protocols: u32,
    delete: u32,
    state: u32,
    clients: u32,
    active: u32,
}
struct Host {
    c: RustConnection,
    root: u32,
    cmap: u32,
    visual: u32,
    gc: u32,
    theme: FrameTheme,
    font_w: u16,
    font_h: u16,
    ascent: i16,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    colors: HashMap<u32, u32>,
    known: BTreeMap<u32, Managed>,
    order: Vec<u32>,
    active: Option<u32>,
    atoms: Atoms,
    drag: Option<(u32, i16, i16, i32, i32)>,
    last_sys: Option<(u32, u32)>,
    hit: BTreeMap<u32, (Option<FrameRect>, Option<FrameRect>)>,
}
fn tolerant(r: Result<(), ReplyError>) -> R<bool> {
    match r {
        Ok(()) => Ok(true),
        Err(ReplyError::X11Error(e))
            if matches!(e.error_kind, ErrorKind::Window | ErrorKind::Match) =>
        {
            Ok(false)
        }
        Err(e) => Err(e.into()),
    }
}
impl Host {
    fn connect(display: &str, config: &str, rc: &str) -> R<Self> {
        if !display.starts_with(':')
            || display.len() > 20
            || !display[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Err("explicit isolated local X11 display required".into());
        }
        let theme = FrameTheme::load(config, rc)?;
        let (c, n) = RustConnection::connect(Some(display))?;
        let screen = &c.setup().roots[n];
        let (root, cmap, visual) = (screen.root, screen.default_colormap, screen.root_visual);
        // Only an empty private display, not a live user's desktop.
        if !c.query_tree(root)?.reply()?.children.is_empty() {
            return Err("framed host requires an empty private X11 display".into());
        }
        c.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY),
        )?
        .check()?;
        let font = c.generate_id()?;
        c.open_font(font, b"fixed")?.check()?;
        let fm = c.query_font(font)?.reply()?;
        let font_w = fm.max_bounds.character_width.max(1) as u16;
        let font_h = (fm.font_ascent + fm.font_descent).max(1) as u16;
        let ascent = fm.font_ascent;
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            root,
            &CreateGCAux::new().font(font).graphics_exposures(0),
        )?
        .check()?;
        c.close_font(font)?.check()?;
        let atom = |name: &[u8]| -> R<u32> { Ok(c.intern_atom(false, name)?.reply()?.atom) };
        let atoms = Atoms {
            protocols: atom(b"WM_PROTOCOLS")?,
            delete: atom(b"WM_DELETE_WINDOW")?,
            state: atom(b"WM_STATE")?,
            clients: atom(b"_NET_CLIENT_LIST")?,
            active: atom(b"_NET_ACTIVE_WINDOW")?,
        };
        let style = CaptionStyle {
            minimize_button: false,
            maximize_button: false,
            ..Default::default()
        };
        let metric = original::render(&theme, 128, 96, "", (font_w, font_h), style, true, &[])?;
        let cr = metric.client_rect;
        let (left, top, right, bottom) = (cr.left, cr.top, 128 - cr.right, 96 - cr.bottom);
        if left < 0
            || top < 0
            || right < 0
            || bottom < 0
            || top > 64
            || left > 64
            || right > 64
            || bottom > 64
        {
            return Err("invalid original client geometry".into());
        }
        let mut host = Self {
            c,
            root,
            cmap,
            visual,
            gc,
            theme,
            font_w,
            font_h,
            ascent,
            left,
            top,
            right,
            bottom,
            colors: HashMap::new(),
            known: BTreeMap::new(),
            order: Vec::new(),
            active: None,
            atoms,
            drag: None,
            last_sys: None,
            hit: BTreeMap::new(),
        };
        // Original configured background color, not a baked theme asset.
        let desktop = host.theme.colors[1];
        let rgb = ((desktop & 255) << 16) | (desktop & 0xff00) | ((desktop >> 16) & 255);
        let bg = host.color(rgb)?;
        host.c
            .change_window_attributes(root, &ChangeWindowAttributesAux::new().background_pixel(bg))?
            .check()?;
        host.c.clear_area(false, root, 0, 0, 0, 0)?.check()?;
        host.publish()?;
        Ok(host)
    }
    fn color(&mut self, rgb: u32) -> R<u32> {
        if let Some(p) = self.colors.get(&rgb) {
            return Ok(*p);
        }
        let p = self
            .c
            .alloc_color(
                self.cmap,
                ((rgb >> 16) & 255) as u16 * 257,
                ((rgb >> 8) & 255) as u16 * 257,
                (rgb & 255) as u16 * 257,
            )?
            .reply()?
            .pixel;
        self.colors.insert(rgb, p);
        Ok(p)
    }
    fn publish(&self) -> R<()> {
        self.c
            .change_property32(
                PropMode::REPLACE,
                self.root,
                self.atoms.clients,
                AtomEnum::WINDOW,
                &self.order,
            )?
            .check()?;
        self.c
            .change_property32(
                PropMode::REPLACE,
                self.root,
                self.atoms.active,
                AtomEnum::WINDOW,
                &[self.active.unwrap_or(0)],
            )?
            .check()?;
        self.c.flush()?;
        Ok(())
    }
    fn title(&self, w: u32) -> String {
        self.c
            .get_property(false, w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 80)
            .ok()
            .and_then(|r| r.reply().ok())
            .map(|r| {
                r.value
                    .into_iter()
                    .filter(|b| *b != 0)
                    .take(78)
                    .map(|b| {
                        if b.is_ascii_graphic() || b == b' ' {
                            b as char
                        } else {
                            '?'
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn dimensions(&self, w: u16, h: u16) -> (u16, u16) {
        (
            (i32::from(w) + self.left + self.right) as u16,
            (i32::from(h) + self.top + self.bottom) as u16,
        )
    }
    fn draw(&mut self, client: u32) -> R<()> {
        let Some(m) = self.known.get(&client).copied() else {
            return Ok(());
        };
        let (fw, fh) = self.dimensions(m.w, m.h);
        let title = self.title(client);
        let style = CaptionStyle {
            minimize_button: false,
            maximize_button: false,
            ..Default::default()
        };
        let img = original::render(
            &self.theme,
            fw as u32,
            fh as u32,
            &title,
            (self.font_w, self.font_h),
            style,
            self.active == Some(client),
            &[],
        )?;
        if img.client_rect
            != FrameRect::new(
                self.left,
                self.top,
                i32::from(fw) - self.right,
                i32::from(fh) - self.bottom,
            )
        {
            return Err("original client rectangle mismatch".into());
        }
        let sys = img
            .glyphs
            .iter()
            .find(|g| g.kind == CaptionGlyph::SystemMenu)
            .map(|g| g.rect);
        self.hit.insert(client, (img.caption_rect, sys));
        // Raster only the original non-client pixels. The native X11 child
        // owns its client area and is never painted over by the host.
        let mut runs = BTreeMap::<u32, Vec<Rectangle>>::new();
        for y in 0..i32::from(fh) {
            let spans = if y < self.top || y >= i32::from(fh) - self.bottom {
                [(0, i32::from(fw)), (0, 0)]
            } else {
                [(0, self.left), (i32::from(fw) - self.right, i32::from(fw))]
            };
            for (start, end) in spans {
                let mut a = start;
                while a < end {
                    let v = img.pixels[y as usize * fw as usize + a as usize];
                    let mut b = a + 1;
                    while b < end && img.pixels[y as usize * fw as usize + b as usize] == v {
                        b += 1;
                    }
                    runs.entry(v).or_default().push(Rectangle {
                        x: a as i16,
                        y: y as i16,
                        width: (b - a) as u16,
                        height: 1,
                    });
                    a = b;
                }
            }
        }
        for (rgb, rects) in runs {
            let cp = self.color(rgb)?;
            self.c
                .change_gc(self.gc, &ChangeGCAux::new().foreground(cp))?;
            for chunk in rects.chunks(2048) {
                self.c.poly_fill_rectangle(m.frame, self.gc, chunk)?;
            }
        }
        for r in img.text {
            let clip = r.clip;
            if clip.right <= clip.left || clip.bottom <= clip.top {
                continue;
            }
            let px = self.color(r.color)?;
            self.c
                .change_gc(self.gc, &ChangeGCAux::new().foreground(px))?;
            self.c.set_clip_rectangles(
                ClipOrdering::UNSORTED,
                self.gc,
                0,
                0,
                &[Rectangle {
                    x: clip.left as i16,
                    y: clip.top as i16,
                    width: (clip.right - clip.left) as u16,
                    height: (clip.bottom - clip.top) as u16,
                }],
            )?;
            let bytes = r.text.as_bytes();
            let mut item = Vec::with_capacity(bytes.len() + 2);
            item.push(bytes.len() as u8);
            item.push(0);
            item.extend_from_slice(bytes);
            self.c.poly_text8(
                m.frame,
                self.gc,
                r.x as i16,
                r.y as i16 + self.ascent,
                &item,
            )?;
            self.c
                .change_gc(self.gc, &ChangeGCAux::new().clip_mask(NONE))?;
        }
        self.c.flush()?;
        Ok(())
    }
    fn notify(&self, m: Managed) -> R<()> {
        let ev = ConfigureNotifyEvent {
            response_type: CONFIGURE_NOTIFY_EVENT,
            sequence: 0,
            event: m.client,
            window: m.client,
            above_sibling: NONE,
            x: (m.x + self.left) as i16,
            y: (m.y + self.top) as i16,
            width: m.w,
            height: m.h,
            border_width: 0,
            override_redirect: false,
        };
        tolerant(
            self.c
                .send_event(false, m.client, EventMask::STRUCTURE_NOTIFY, ev)?
                .check(),
        )?;
        Ok(())
    }
    fn adopt(&mut self, w: u32) -> R<()> {
        if self.known.contains_key(&w) {
            self.c.map_window(w)?.check()?;
            return Ok(());
        }
        let attrs = match self.c.get_window_attributes(w)?.reply() {
            Ok(v) => v,
            Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if attrs.override_redirect || attrs.class != WindowClass::INPUT_OUTPUT {
            self.c.map_window(w)?.check()?;
            return Ok(());
        }
        let g = self.c.get_geometry(w)?.reply()?;
        if g.width > 4000 || g.height > 4000 {
            return Err("client geometry exceeds bounded original renderer".into());
        }
        let cw = g.width.max(32);
        let ch = g.height.max(32);
        let (fw, fh) = self.dimensions(cw, ch);
        let frame = self.c.generate_id()?;
        let x = i32::from(g.x).max(0);
        let y = i32::from(g.y).max(0);
        let bg = self.color(0xc0c0c0)?;
        self.c
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                frame,
                self.root,
                x as i16,
                y as i16,
                fw,
                fh,
                0,
                WindowClass::INPUT_OUTPUT,
                self.visual,
                &CreateWindowAux::new().background_pixel(bg).event_mask(
                    EventMask::EXPOSURE
                        | EventMask::SUBSTRUCTURE_REDIRECT
                        | EventMask::SUBSTRUCTURE_NOTIFY
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE
                        | EventMask::BUTTON_MOTION
                        | EventMask::ENTER_WINDOW,
                ),
            )?
            .check()?;
        self.c.change_save_set(SetMode::INSERT, w)?.check()?;
        self.c
            .change_window_attributes(
                w,
                &ChangeWindowAttributesAux::new()
                    .event_mask(EventMask::PROPERTY_CHANGE | EventMask::ENTER_WINDOW),
            )?
            .check()?;
        self.c
            .configure_window(
                w,
                &ConfigureWindowAux::new()
                    .border_width(0)
                    .width(u32::from(cw))
                    .height(u32::from(ch)),
            )?
            .check()?;
        self.c
            .reparent_window(w, frame, self.left as i16, self.top as i16)?
            .check()?;
        let m = Managed {
            client: w,
            frame,
            x,
            y,
            w: cw,
            h: ch,
        };
        self.known.insert(w, m);
        self.order.push(w);
        self.c
            .change_property32(
                PropMode::REPLACE,
                w,
                self.atoms.state,
                self.atoms.state,
                &[1, 0],
            )?
            .check()?;
        self.c.map_window(w)?.check()?;
        self.c.map_window(frame)?.check()?;
        self.notify(m)?;
        self.activate(w, true)?;
        self.draw(w)?;
        self.publish()
    }
    fn activate(&mut self, w: u32, raise: bool) -> R<()> {
        let Some(m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        if raise {
            tolerant(
                self.c
                    .configure_window(
                        m.frame,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    )?
                    .check(),
            )?;
        }
        if self.active == Some(w) {
            return Ok(());
        }
        if tolerant(
            self.c
                .set_input_focus(InputFocus::PARENT, w, CURRENT_TIME)?
                .check(),
        )? {
            let old = self.active.replace(w);
            if let Some(v) = old {
                self.draw(v)?;
            }
            self.draw(w)?;
            self.publish()?;
        }
        Ok(())
    }
    fn client(&self, frame: u32) -> Option<u32> {
        self.known
            .values()
            .find(|m| m.frame == frame)
            .map(|m| m.client)
    }
    fn remove(&mut self, w: u32, withdraw: bool) -> R<()> {
        let Some(m) = self.known.remove(&w) else {
            return Ok(());
        };
        self.order.retain(|x| *x != w);
        self.hit.remove(&w);
        if withdraw {
            tolerant(
                self.c
                    .reparent_window(
                        w,
                        self.root,
                        (m.x + self.left) as i16,
                        (m.y + self.top) as i16,
                    )?
                    .check(),
            )?;
            tolerant(self.c.change_save_set(SetMode::DELETE, w)?.check())?;
            tolerant(self.c.delete_property(w, self.atoms.state)?.check())?;
        }
        tolerant(self.c.destroy_window(m.frame)?.check())?;
        if self.active == Some(w) {
            self.active = None;
            if let Some(&v) = self.order.last() {
                self.activate(v, true)?;
            }
        }
        self.publish()
    }
    fn configure(&mut self, e: ConfigureRequestEvent) -> R<()> {
        if let Some(mut m) = self.known.get(&e.window).copied() {
            if e.value_mask.contains(ConfigWindow::X) {
                m.x = i32::from(e.x) - self.left;
            }
            if e.value_mask.contains(ConfigWindow::Y) {
                m.y = i32::from(e.y) - self.top;
            }
            if e.value_mask.contains(ConfigWindow::WIDTH) {
                m.w = e.width.clamp(32, 4000);
            }
            if e.value_mask.contains(ConfigWindow::HEIGHT) {
                m.h = e.height.clamp(32, 4000);
            }
            m.x = m.x.clamp(-15000, 15000);
            m.y = m.y.clamp(-15000, 15000);
            let (fw, fh) = self.dimensions(m.w, m.h);
            let aux = ConfigureWindowAux::new()
                .x(m.x)
                .y(m.y)
                .width(u32::from(fw))
                .height(u32::from(fh));
            let aux = if e.value_mask.contains(ConfigWindow::STACK_MODE) {
                aux.stack_mode(e.stack_mode)
            } else {
                aux
            };
            tolerant(self.c.configure_window(m.frame, &aux)?.check())?;
            tolerant(
                self.c
                    .configure_window(
                        m.client,
                        &ConfigureWindowAux::new()
                            .x(self.left)
                            .y(self.top)
                            .width(u32::from(m.w))
                            .height(u32::from(m.h)),
                    )?
                    .check(),
            )?;
            self.known.insert(m.client, m);
            self.notify(m)?;
            self.draw(m.client)?;
        } else {
            tolerant(
                self.c
                    .configure_window(e.window, &ConfigureWindowAux::from_configure_request(&e))?
                    .check(),
            )?;
        }
        Ok(())
    }
    fn cooperative_close(&self, w: u32, time: u32) -> R<()> {
        let p = self
            .c
            .get_property(false, w, self.atoms.protocols, AtomEnum::ATOM, 0, 128)?
            .reply()?;
        if p.value32()
            .is_some_and(|mut ids| ids.any(|id| id == self.atoms.delete))
        {
            let event = ClientMessageEvent::new(
                32,
                w,
                self.atoms.protocols,
                [self.atoms.delete, time, 0, 0, 0],
            );
            tolerant(
                self.c
                    .send_event(false, w, EventMask::NO_EVENT, event)?
                    .check(),
            )?;
        }
        Ok(())
    }
    fn run(mut self) -> R<()> {
        println!("NATIVE_X11_HOST_WM_READY original_frame=true");
        io::stdout().flush()?;
        loop {
            match self.c.wait_for_event()? {
                Event::MapRequest(e) if e.parent == self.root => self.adopt(e.window)?,
                Event::MapRequest(e) if self.known.contains_key(&e.window) => {
                    tolerant(self.c.map_window(e.window)?.check())?;
                }
                Event::ConfigureRequest(e) => self.configure(e)?,
                Event::Expose(e) if e.count == 0 => {
                    if let Some(w) = self.client(e.window) {
                        self.draw(w)?;
                    }
                }
                Event::PropertyNotify(e) if e.atom == u32::from(AtomEnum::WM_NAME) => {
                    self.draw(e.window)?
                }
                Event::EnterNotify(e) if e.mode == NotifyMode::NORMAL => {
                    let w = self.client(e.event).unwrap_or(e.event);
                    self.activate(w, false)?;
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if let Some(w) = self.client(e.event) {
                        self.activate(w, true)?;
                        let (cap, sys) = self.hit.get(&w).copied().unwrap_or((None, None));
                        let inside = |r: FrameRect| {
                            i32::from(e.event_x) >= r.left
                                && i32::from(e.event_x) < r.right
                                && i32::from(e.event_y) >= r.top
                                && i32::from(e.event_y) < r.bottom
                        };
                        let sys = sys.is_some_and(inside);
                        if sys || cap.is_some_and(inside) {
                            if sys {
                                if self
                                    .last_sys
                                    .is_some_and(|(id, t)| id == w && e.time.wrapping_sub(t) < 500)
                                {
                                    self.cooperative_close(w, e.time)?;
                                    self.last_sys = None;
                                } else {
                                    self.last_sys = Some((w, e.time));
                                }
                            } else if let Some(m) = self.known.get(&w) {
                                self.drag = Some((w, e.root_x, e.root_y, m.x, m.y));
                            }
                        }
                    }
                }
                Event::ButtonRelease(_) => self.drag = None,
                Event::MotionNotify(e) => {
                    if let Some((w, x, y, ox, oy)) = self.drag {
                        if let Some(m) = self.known.get_mut(&w) {
                            m.x = (ox + i32::from(e.root_x) - i32::from(x)).clamp(-15000, 15000);
                            m.y = (oy + i32::from(e.root_y) - i32::from(y)).clamp(-15000, 15000);
                            self.c.configure_window(
                                m.frame,
                                &ConfigureWindowAux::new().x(m.x).y(m.y),
                            )?;
                        }
                    }
                }
                Event::UnmapNotify(e)
                    if self
                        .known
                        .get(&e.window)
                        .is_some_and(|m| m.frame == e.event) =>
                {
                    self.remove(e.window, true)?
                }
                Event::DestroyNotify(e) if self.known.contains_key(&e.window) => {
                    self.remove(e.window, false)?
                }
                Event::ClientMessage(e) if e.type_ == self.atoms.active && e.format == 32 => {
                    self.activate(e.window, true)?
                }
                _ => {}
            }
            self.c.flush()?;
        }
    }
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 || args[2] != "--display" {
        return Err(
            "usage: win31-framed-wm CONFIG.ASM RC_MED.RC --display :N (empty private X11 display)"
                .into(),
        );
    }
    Host::connect(&args[3], &args[0], &args[1])?.run()
}
