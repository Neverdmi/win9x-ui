//! Private X11 session host that draws the original USER non-client frame.
#[path = "../win16_frame_original.rs"]
mod original;
#[path = "../wm_window_policy.rs"]
mod policy;
#[path = "../wm_hotkeys.rs"]
mod wm_hotkeys;
use policy::{ShelfLayout, SizeHints, Span, PAD};
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    io::{self, Write},
};
use win31_linux::win16_frame::{
    load_normal_cursor, CaptionGlyph, CaptionStyle, FrameRect, FrameTheme, MonoCursor,
};
use wm_hotkeys::{Action, Hotkeys, Launches};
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
    minimized: bool,
    above: bool,
    restore: Option<Geometry>,
    hints: SizeHints,
}
#[derive(Clone, Copy, Debug)]
struct Geometry {
    x: i32,
    y: i32,
    w: u16,
    h: u16,
}
impl Managed {
    fn geometry(self) -> Geometry {
        Geometry {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        }
    }
    fn set_geometry(&mut self, g: Geometry) {
        self.x = g.x;
        self.y = g.y;
        self.w = g.w;
        self.h = g.h;
    }
}
#[derive(Clone, Copy, Default)]
struct Hit {
    caption: Option<FrameRect>,
    sys: Option<FrameRect>,
    min: Option<FrameRect>,
    max: Option<FrameRect>,
}
#[derive(Clone, Copy, Default)]
struct Edges {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}
impl Edges {
    fn has(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}
#[derive(Clone, Copy)]
enum DragKind {
    Move,
    Resize(Edges),
}
#[derive(Clone, Copy)]
struct Drag {
    client: u32,
    x: i16,
    y: i16,
    old: Geometry,
    kind: DragKind,
}
struct Atoms {
    protocols: u32,
    delete: u32,
    state: u32,
    clients: u32,
    active: u32,
    net_state: u32,
    above: u32,
    hidden: u32,
    max_h: u32,
    max_v: u32,
    change_state: u32,
    reload: u32,
    shelf_window: u32,
    shelf_ids: u32,
    shelf_visible: u32,
}
struct Shelf {
    window: u32,
    width: u16,
    root_height: u16,
    height: u16,
    page: usize,
    mapped: bool,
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
    drag: Option<Drag>,
    last_sys: Option<(u32, u32)>,
    last_title: Option<(u32, u32, i16, i16)>,
    hit: BTreeMap<u32, Hit>,
    launches: Launches,
    hotkeys: Hotkeys,
    display: String,
    shelf: Shelf,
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
fn install_cursor(c: &RustConnection, root: u32, cursor: &MonoCursor) -> R<()> {
    let source = c.generate_id()?;
    let mask = c.generate_id()?;
    let gc = c.generate_id()?;
    let id = c.generate_id()?;
    c.create_pixmap(1, source, root, cursor.width, cursor.height)?
        .check()?;
    c.create_pixmap(1, mask, root, cursor.width, cursor.height)?
        .check()?;
    c.create_gc(
        gc,
        source,
        &CreateGCAux::new().foreground(0).graphics_exposures(0),
    )?
    .check()?;
    let area = Rectangle {
        x: 0,
        y: 0,
        width: cursor.width,
        height: cursor.height,
    };
    c.poly_fill_rectangle(source, gc, &[area])?.check()?;
    c.poly_fill_rectangle(mask, gc, &[area])?.check()?;
    c.change_gc(gc, &ChangeGCAux::new().foreground(1))?
        .check()?;
    let mut black = Vec::new();
    let mut opaque = Vec::new();
    for (i, value) in cursor.pixels.iter().enumerate() {
        let Some(dark) = value else { continue };
        let pt = Point {
            x: (i % usize::from(cursor.width)) as i16,
            y: (i / usize::from(cursor.width)) as i16,
        };
        opaque.push(pt);
        if *dark {
            black.push(pt);
        }
    }
    if !black.is_empty() {
        c.poly_point(CoordMode::ORIGIN, source, gc, &black)?
            .check()?;
    }
    c.poly_point(CoordMode::ORIGIN, mask, gc, &opaque)?
        .check()?;
    c.create_cursor(
        id,
        source,
        mask,
        0,
        0,
        0,
        65535,
        65535,
        65535,
        cursor.hot_x,
        cursor.hot_y,
    )?
    .check()?;
    c.change_window_attributes(root, &ChangeWindowAttributesAux::new().cursor(id))?
        .check()?;
    c.free_gc(gc)?.check()?;
    c.free_pixmap(source)?.check()?;
    c.free_pixmap(mask)?.check()?;
    // The root window and its descendants retain the cursor reference.
    c.free_cursor(id)?.check()?;
    c.flush()?;
    Ok(())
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
            &ChangeWindowAttributesAux::new().event_mask(
                EventMask::SUBSTRUCTURE_REDIRECT
                    | EventMask::SUBSTRUCTURE_NOTIFY
                    | EventMask::PROPERTY_CHANGE
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        install_cursor(&c, root, &load_normal_cursor(rc)?)?;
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
            net_state: atom(b"_NET_WM_STATE")?,
            above: atom(b"_NET_WM_STATE_ABOVE")?,
            hidden: atom(b"_NET_WM_STATE_HIDDEN")?,
            max_h: atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?,
            max_v: atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?,
            change_state: atom(b"WM_CHANGE_STATE")?,
            reload: atom(b"_WINUI_RELOAD_BINDINGS")?,
            shelf_window: atom(b"_WINUI_MINIMIZED_SHELF")?,
            shelf_ids: atom(b"_WINUI_MINIMIZED_WINDOWS")?,
            shelf_visible: atom(b"_WINUI_SHELF_VISIBLE")?,
        };
        let style = CaptionStyle::default();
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
        let geometry = c.get_geometry(root)?.reply()?;
        let shelf_window = c.generate_id()?;
        let shelf_height = (font_h + 18)
            .clamp(30, 44)
            .min(geometry.height.saturating_sub(32).max(1));
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            shelf_window,
            root,
            0,
            geometry.height.saturating_sub(shelf_height) as i16,
            geometry.width,
            shelf_height,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new().override_redirect(1).event_mask(
                EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE,
            ),
        )?
        .check()?;
        c.change_property8(
            PropMode::REPLACE,
            shelf_window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Minimized windows",
        )?
        .check()?;
        c.change_property32(
            PropMode::REPLACE,
            root,
            atoms.shelf_window,
            AtomEnum::WINDOW,
            &[shelf_window],
        )?
        .check()?;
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
            last_title: None,
            hit: BTreeMap::new(),
            launches: Launches::from_env().unwrap_or_else(|e| {
                eprintln!("launch map ignored: {e}");
                Launches::default()
            }),
            hotkeys: Hotkeys::default(),
            display: display.to_string(),
            shelf: Shelf {
                window: shelf_window,
                width: geometry.width,
                root_height: geometry.height,
                height: shelf_height,
                page: 0,
                mapped: false,
            },
        };
        host.reload_bindings();
        // Original configured background color, not a baked theme asset.
        let desktop = host.theme.colors[1];
        let rgb = ((desktop & 255) << 16) | (desktop & 0xff00) | ((desktop >> 16) & 255);
        let bg = host.color(rgb)?;
        host.c
            .change_window_attributes(root, &ChangeWindowAttributesAux::new().background_pixel(bg))?
            .check()?;
        host.c.clear_area(false, root, 0, 0, 0, 0)?.check()?;
        host.sync_shelf()?;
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
    fn read_hints(&self, window: u32) -> SizeHints {
        let values = self
            .c
            .get_property(
                false,
                window,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                0,
                18,
            )
            .ok()
            .and_then(|r| r.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect::<Vec<_>>()))
            .unwrap_or_default();
        SizeHints::parse(&values)
    }
    fn update_hints(&mut self, w: u32) -> R<()> {
        let Some(mut m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        m.hints = self.read_hints(w);
        if m.restore.is_some() && m.hints.fixed() {
            if let Some(saved) = m.restore.take() {
                m.set_geometry(saved);
            }
        } else if m.restore.is_some() {
            m.set_geometry(self.max_geometry(m.hints));
        }
        self.apply_geometry(m, None)
    }
    fn shelf_reserved(&self) -> u16 {
        if self.shelf.mapped {
            self.shelf.height
        } else {
            0
        }
    }
    fn max_geometry(&self, hints: SizeHints) -> Geometry {
        let w = i32::from(self.shelf.width) - self.left - self.right;
        let h = i32::from(self.shelf.root_height.saturating_sub(self.shelf_reserved()))
            - self.top
            - self.bottom;
        let (w, h) = hints.constrain(w, h);
        Geometry { x: 0, y: 0, w, h }
    }
    fn minimized_ids(&self) -> Vec<u32> {
        self.order
            .iter()
            .copied()
            .filter(|w| self.known.get(w).is_some_and(|m| m.minimized))
            .collect()
    }
    fn raise_shelf(&self) -> R<()> {
        if self.shelf.mapped {
            self.c
                .configure_window(
                    self.shelf.window,
                    &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                )?
                .check()?;
        }
        Ok(())
    }
    fn sync_shelf(&mut self) -> R<()> {
        let ids = self.minimized_ids();
        let g = self.c.get_geometry(self.root)?.reply()?;
        let height = (self.font_h + 18)
            .clamp(30, 44)
            .min(g.height.saturating_sub(32).max(1));
        let changed = g.width != self.shelf.width
            || g.height != self.shelf.root_height
            || height != self.shelf.height
            || self.shelf.mapped == ids.is_empty();
        self.shelf.width = g.width;
        self.shelf.root_height = g.height;
        self.shelf.height = height;
        if ids.is_empty() {
            if self.shelf.mapped {
                self.c.unmap_window(self.shelf.window)?.check()?;
            }
            self.shelf.mapped = false;
            self.shelf.page = 0;
        } else {
            self.c
                .configure_window(
                    self.shelf.window,
                    &ConfigureWindowAux::new()
                        .x(0)
                        .y(i32::from(g.height.saturating_sub(height)))
                        .width(u32::from(g.width))
                        .height(u32::from(height))
                        .stack_mode(StackMode::ABOVE),
                )?
                .check()?;
            if !self.shelf.mapped {
                self.c.map_window(self.shelf.window)?.check()?;
            }
            self.shelf.mapped = true;
        }
        self.c
            .change_property32(
                PropMode::REPLACE,
                self.shelf.window,
                self.atoms.shelf_ids,
                AtomEnum::WINDOW,
                &ids,
            )?
            .check()?;
        if changed {
            // Keep saved normal geometry intact; only the maximized work area
            // changes when the shelf or actual root dimensions change.
            let maximized: Vec<_> = self
                .known
                .values()
                .copied()
                .filter(|m| m.restore.is_some())
                .collect();
            for mut m in maximized {
                m.set_geometry(self.max_geometry(m.hints));
                self.apply_geometry(m, None)?;
            }
        }
        self.draw_shelf()?;
        self.raise_shelf()
    }
    fn shelf_rect(&mut self, x: u16, y: u16, w: u16, h: u16, color: usize) -> R<()> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        let c = self.theme.colors[color];
        let rgb = ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255);
        let px = self.color(rgb)?;
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(px))?;
        self.c.poly_fill_rectangle(
            self.shelf.window,
            self.gc,
            &[Rectangle {
                x: x as i16,
                y: y as i16,
                width: w,
                height: h,
            }],
        )?;
        Ok(())
    }
    fn shelf_button(&mut self, r: Span) -> R<()> {
        let y = PAD;
        let h = self.shelf.height.saturating_sub(2 * PAD);
        if h < 3 || r.w < 3 {
            return Ok(());
        }
        self.shelf_rect(r.x, y, r.w, h, 6)?;
        self.shelf_rect(r.x + 1, y + 1, r.w - 2, h - 2, 15)?;
        self.shelf_rect(r.x + 1, y + 1, r.w - 2, 1, 20)?;
        self.shelf_rect(r.x + 1, y + 1, 1, h - 2, 20)?;
        self.shelf_rect(r.x + 1, y + h - 2, r.w - 2, 1, 16)?;
        self.shelf_rect(r.x + r.w - 2, y + 1, 1, h - 2, 16)?;
        Ok(())
    }
    fn shelf_text(&mut self, r: Span, x: u16, text: &str, color: usize) -> R<()> {
        let right = r.x.saturating_add(r.w).saturating_sub(3);
        let n = usize::from(right.saturating_sub(x) / self.font_w).min(78);
        if n == 0 {
            return Ok(());
        }
        let mut text = text.as_bytes().to_vec();
        if text.len() > n {
            text.truncate(n);
            if n >= 3 {
                text[n - 3..].copy_from_slice(b"...");
            }
        }
        let c = self.theme.colors[color];
        let rgb = ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255);
        let px = self.color(rgb)?;
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(px))?;
        let mut item = vec![text.len() as u8, 0];
        item.extend(text);
        let y =
            (i32::from(self.shelf.height) - i32::from(self.font_h)) / 2 + i32::from(self.ascent);
        self.c
            .poly_text8(self.shelf.window, self.gc, x as i16, y as i16, &item)?;
        Ok(())
    }
    fn shelf_icon(&mut self, r: Span) -> R<u16> {
        let Some(icon) = self.theme.glyph_bitmap(3) else {
            return Ok(r.x + 4);
        };
        let w = icon.width as u16;
        let h = icon.height as u16;
        if r.w < w + 14 || self.shelf.height < h + 4 {
            return Ok(r.x + 4);
        }
        let x = r.x + 4;
        let y = (self.shelf.height - h) / 2;
        let mut colors = BTreeMap::<u32, Vec<Rectangle>>::new();
        for yy in 0..h {
            let mut xx = 0;
            while xx < w {
                let rgb = icon.pixels[usize::from(yy) * usize::from(w) + usize::from(xx)];
                let mut end = xx + 1;
                while end < w
                    && icon.pixels[usize::from(yy) * usize::from(w) + usize::from(end)] == rgb
                {
                    end += 1;
                }
                colors.entry(rgb).or_default().push(Rectangle {
                    x: (x + xx) as i16,
                    y: (y + yy) as i16,
                    width: end - xx,
                    height: 1,
                });
                xx = end;
            }
        }
        for (rgb, rects) in colors {
            let px = self.color(rgb)?;
            self.c
                .change_gc(self.gc, &ChangeGCAux::new().foreground(px))?;
            self.c
                .poly_fill_rectangle(self.shelf.window, self.gc, &rects)?;
        }
        Ok(x + w + 4)
    }
    fn draw_shelf(&mut self) -> R<()> {
        let ids = self.minimized_ids();
        let layout = ShelfLayout::new(self.shelf.width, ids.len(), self.shelf.page);
        self.shelf.page = layout.page;
        let visible: Vec<_> = layout
            .visible
            .iter()
            .filter_map(|(i, _)| ids.get(*i).copied())
            .collect();
        self.c
            .change_property32(
                PropMode::REPLACE,
                self.shelf.window,
                self.atoms.shelf_visible,
                AtomEnum::WINDOW,
                &visible,
            )?
            .check()?;
        if !self.shelf.mapped {
            return Ok(());
        }
        self.shelf_rect(0, 0, self.shelf.width, self.shelf.height, 1)?;
        self.shelf_rect(0, 0, self.shelf.width, 1, 6)?;
        self.shelf_rect(0, 1, self.shelf.width, 1, 20)?;
        if let Some(r) = layout.prev {
            self.shelf_button(r)?;
            self.shelf_text(r, r.x + 5, "<", if layout.page == 0 { 17 } else { 18 })?;
        }
        if let Some(r) = layout.next {
            self.shelf_button(r)?;
            self.shelf_text(
                r,
                r.x + 5,
                ">",
                if layout.page == layout.last_page {
                    17
                } else {
                    18
                },
            )?;
        }
        for (index, r) in layout.visible {
            let Some(id) = ids.get(index) else { continue };
            self.shelf_button(r)?;
            let x = self.shelf_icon(r)?;
            let mut title = self.title(*id);
            if title.is_empty() {
                title = format!("Window {id}");
            }
            self.shelf_text(r, x, &title, 18)?;
        }
        self.c.flush()?;
        Ok(())
    }
    fn shelf_press(&mut self, e: ButtonPressEvent) -> R<()> {
        let ids = self.minimized_ids();
        let layout = ShelfLayout::new(self.shelf.width, ids.len(), self.shelf.page);
        if e.detail == 4 {
            self.shelf.page = layout.page.saturating_sub(1);
        } else if e.detail == 5 {
            self.shelf.page = (layout.page + 1).min(layout.last_page);
        } else if e.detail == 1
            && e.event_x >= 0
            && e.event_y >= i16::try_from(PAD).unwrap()
            && e.event_y < i16::try_from(self.shelf.height.saturating_sub(PAD)).unwrap()
        {
            let x = e.event_x as u16;
            if layout.prev.is_some_and(|r| r.contains(x)) {
                self.shelf.page = layout.page.saturating_sub(1);
            } else if layout.next.is_some_and(|r| r.contains(x)) {
                self.shelf.page = (layout.page + 1).min(layout.last_page);
            } else if let Some((i, _)) = layout.visible.iter().find(|(_, r)| r.contains(x)) {
                if let Some(id) = ids.get(*i) {
                    return self.activate(*id, true);
                }
            }
        }
        self.draw_shelf()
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
        if m.minimized {
            return Ok(());
        }
        let style = CaptionStyle {
            maximized: m.restore.is_some(),
            maximize_button: !m.hints.fixed(),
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
        let glyph = |kind| img.glyphs.iter().find(|g| g.kind == kind).map(|g| g.rect);
        self.hit.insert(
            client,
            Hit {
                caption: img.caption_rect,
                sys: glyph(CaptionGlyph::SystemMenu),
                min: glyph(CaptionGlyph::Minimize),
                max: glyph(CaptionGlyph::Maximize).or_else(|| glyph(CaptionGlyph::Restore)),
            },
        );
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
            self.activate(w, true)?;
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
        let hints = self.read_hints(w);
        let (cw, ch) = hints.constrain(i32::from(g.width), i32::from(g.height));
        let (fw, fh) = self.dimensions(cw, ch);
        let frame = self.c.generate_id()?;
        // Original group layouts have fixed coordinates. At first mapping,
        // keep the entire frame visible where it fits; for larger windows
        // keep the upper-left caption accessible instead of opening off-screen.
        let screen = self.c.get_geometry(self.root)?.reply()?;
        let x = i32::from(g.x).clamp(0, i32::from(screen.width.saturating_sub(fw)));
        let work_height = screen.height.saturating_sub(self.shelf_reserved());
        let y = i32::from(g.y).clamp(0, i32::from(work_height.saturating_sub(fh)));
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
                        | EventMask::BUTTON_MOTION,
                ),
            )?
            .check()?;
        self.c.change_save_set(SetMode::INSERT, w)?.check()?;
        self.c
            .change_window_attributes(
                w,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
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
        // A click anywhere in the client (including child controls) selects its
        // window, but must then reach the original application unchanged. The
        // passive grab freezes only the pointer until ReplayPointer.
        match self
            .c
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
            Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => {}
            Err(e) => return Err(e.into()),
        }
        let m = Managed {
            client: w,
            frame,
            x,
            y,
            w: cw,
            h: ch,
            minimized: false,
            above: self
                .c
                .get_property(false, w, self.atoms.net_state, AtomEnum::ATOM, 0, 32)?
                .reply()?
                .value32()
                .is_some_and(|mut v| v.any(|a| a == self.atoms.above)),
            restore: None,
            hints,
        };
        self.known.insert(w, m);
        self.order.push(w);
        self.window_state(m)?;
        self.c.map_window(w)?.check()?;
        self.c.map_window(frame)?.check()?;
        self.notify(m)?;
        self.activate(w, true)?;
        self.draw(w)?;
        self.publish()
    }
    // Honor the original Task Manager's requested topmost property. Other
    // above windows retain their relative order; normal activation stays below.
    fn enforce_above(&self, raised: u32) -> R<()> {
        let Some(m) = self.known.get(&raised) else {
            return Ok(());
        };
        if m.above || !self.known.values().any(|v| v.above && !v.minimized) {
            return Ok(());
        }
        let children = self.c.query_tree(self.root)?.reply()?.children;
        for frame in children {
            if self
                .known
                .values()
                .any(|v| v.frame == frame && v.above && !v.minimized)
            {
                tolerant(
                    self.c
                        .configure_window(
                            frame,
                            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                        )?
                        .check(),
                )?;
            }
        }
        Ok(())
    }
    fn activate(&mut self, w: u32, raise: bool) -> R<()> {
        let Some(mut m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        if m.minimized {
            m.minimized = false;
            if !tolerant(self.c.map_window(m.client)?.check())?
                || !tolerant(self.c.map_window(m.frame)?.check())?
            {
                self.remove(w, false)?;
                return Ok(());
            }
            self.known.insert(w, m);
            self.window_state(m)?;
            self.sync_shelf()?;
            // Reflow may have updated a maximized client's dimensions.
            m = self.known.get(&w).copied().unwrap_or(m);
        }
        if raise {
            tolerant(
                self.c
                    .configure_window(
                        m.frame,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    )?
                    .check(),
            )?;
            self.enforce_above(w)?;
            self.raise_shelf()?;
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
                    .ungrab_button(ButtonIndex::ANY, w, ModMask::ANY)?
                    .check(),
            )?;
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
        self.sync_shelf()?;
        if self.active == Some(w) {
            self.active = None;
            self.activate_visible()?;
        }
        self.publish()
    }
    fn configure(&mut self, e: ConfigureRequestEvent) -> R<()> {
        if let Some(mut m) = self.known.get(&e.window).copied() {
            if m.restore.is_some() {
                self.notify(m)?;
                return Ok(());
            }
            if e.value_mask.contains(ConfigWindow::X) {
                m.x = i32::from(e.x) - self.left;
            }
            if e.value_mask.contains(ConfigWindow::Y) {
                m.y = i32::from(e.y) - self.top;
            }
            if e.value_mask.contains(ConfigWindow::WIDTH) {
                m.w = m.hints.width.constrain(i32::from(e.width));
            }
            if e.value_mask.contains(ConfigWindow::HEIGHT) {
                m.h = m.hints.height.constrain(i32::from(e.height));
            }
            let stack = e
                .value_mask
                .contains(ConfigWindow::STACK_MODE)
                .then_some(e.stack_mode);
            self.apply_geometry(m, stack)?;
        } else {
            tolerant(
                self.c
                    .configure_window(e.window, &ConfigureWindowAux::from_configure_request(&e))?
                    .check(),
            )?;
        }
        Ok(())
    }
    fn window_state(&self, m: Managed) -> R<()> {
        let state = if m.minimized { 3 } else { 1 };
        tolerant(
            self.c
                .change_property32(
                    PropMode::REPLACE,
                    m.client,
                    self.atoms.state,
                    self.atoms.state,
                    &[state, 0],
                )?
                .check(),
        )?;
        let mut bits = Vec::new();
        if m.minimized {
            bits.push(self.atoms.hidden);
        }
        if m.above {
            bits.push(self.atoms.above);
        }
        if m.restore.is_some() {
            bits.extend([self.atoms.max_h, self.atoms.max_v]);
        }
        tolerant(
            self.c
                .change_property32(
                    PropMode::REPLACE,
                    m.client,
                    self.atoms.net_state,
                    AtomEnum::ATOM,
                    &bits,
                )?
                .check(),
        )?;
        Ok(())
    }
    fn apply_geometry(&mut self, mut m: Managed, stack: Option<StackMode>) -> R<()> {
        m.x = m.x.clamp(-15000, 15000);
        m.y = m.y.clamp(-15000, 15000);
        (m.w, m.h) = m.hints.constrain(i32::from(m.w), i32::from(m.h));
        let (fw, fh) = self.dimensions(m.w, m.h);
        let mut aux = ConfigureWindowAux::new()
            .x(m.x)
            .y(m.y)
            .width(u32::from(fw))
            .height(u32::from(fh));
        if let Some(mode) = stack {
            aux = aux.stack_mode(mode);
        }
        if !tolerant(self.c.configure_window(m.frame, &aux)?.check())? {
            return Ok(());
        }
        if stack.is_some() {
            self.enforce_above(m.client)?;
            self.raise_shelf()?;
        }
        if !tolerant(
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
        )? {
            return Ok(());
        }
        self.known.insert(m.client, m);
        self.notify(m)?;
        self.window_state(m)?;
        self.draw(m.client)?;
        Ok(())
    }
    fn activate_visible(&mut self) -> R<()> {
        if let Some(w) = self
            .order
            .iter()
            .rev()
            .copied()
            .find(|w| self.known.get(w).is_some_and(|m| !m.minimized))
        {
            self.activate(w, true)?;
        } else {
            self.active = None;
            tolerant(
                self.c
                    .set_input_focus(InputFocus::PARENT, self.root, CURRENT_TIME)?
                    .check(),
            )?;
            self.publish()?;
        }
        Ok(())
    }
    fn minimize(&mut self, w: u32) -> R<()> {
        let Some(mut m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        if m.minimized {
            return Ok(());
        }
        m.minimized = true;
        self.known.insert(w, m);
        if self.drag.is_some_and(|d| d.client == w) {
            self.drag = None;
        }
        self.window_state(m)?;
        // Hide only the frame. The client remains mapped under it, retaining
        // server resources and avoiding a false client withdrawal.
        tolerant(self.c.unmap_window(m.frame)?.check())?;
        self.sync_shelf()?;
        if self.active == Some(w) {
            self.active = None;
            self.activate_visible()?;
        }
        self.publish()
    }
    fn maximize(&mut self, w: u32, on: Option<bool>) -> R<()> {
        let Some(mut m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        let current = m.restore.is_some();
        let want = on.unwrap_or(!current);
        if want == current {
            return Ok(());
        }
        if want {
            if m.hints.fixed() {
                return Ok(());
            }
            m.restore = Some(m.geometry());
            m.set_geometry(self.max_geometry(m.hints));
        } else if let Some(saved) = m.restore.take() {
            m.set_geometry(saved);
        }
        self.drag = None;
        self.apply_geometry(m, Some(StackMode::ABOVE))
    }
    fn cycle(&mut self) -> R<()> {
        if self.order.is_empty() {
            return Ok(());
        }
        let i = self
            .active
            .and_then(|w| self.order.iter().position(|&x| x == w));
        let w = if let Some(i) = i {
            self.order[(i + 1) % self.order.len()]
        } else {
            *self.order.last().unwrap()
        };
        self.activate(w, true)
    }
    fn reload_bindings(&mut self) {
        self.hotkeys = Hotkeys::load(&self.c, self.root, &self.launches).unwrap_or_else(|e| {
            eprintln!("window shortcuts unavailable: {e}");
            Hotkeys::default()
        });
    }
    fn handle_action(&mut self, a: Action, time: u32) -> R<()> {
        match a {
            Action::Cycle => self.cycle()?,
            Action::Close => {
                if let Some(w) = self.active {
                    self.cooperative_close(w, time)?;
                }
            }
            Action::Maximize => {
                if let Some(w) = self.active {
                    self.maximize(w, None)?;
                }
            }
            Action::Minimize => {
                if let Some(w) = self.active {
                    self.minimize(w)?;
                }
            }
            Action::Terminal | Action::Settings | Action::Files | Action::Tasks => {
                if let Err(e) = self.launches.launch(a, &self.display) {
                    eprintln!("native shortcut launch failed: {e}");
                }
            }
        }
        Ok(())
    }
    fn resize_edges(&self, m: Managed, x: i16, y: i16) -> Edges {
        let (fw, fh) = self.dimensions(m.w, m.h);
        let x = i32::from(x);
        let y = i32::from(y);
        let fw = i32::from(fw);
        let fh = i32::from(fh);
        let mut e = Edges {
            left: x < self.left,
            right: x >= fw - self.right,
            top: y < self.bottom,
            bottom: y >= fh - self.bottom,
        };
        let (sx, sy) = self.theme.button_size();
        let cx = i32::try_from(sx).unwrap_or(18) + self.left;
        let cy = i32::try_from(sy).unwrap_or(16) + self.bottom;
        if e.left || e.right {
            if y < cy {
                e.top = true;
            } else if y >= fh - cy {
                e.bottom = true;
            }
        }
        if e.top || e.bottom {
            if x < cx {
                e.left = true;
            } else if x >= fw - cx {
                e.right = true;
            }
        }
        if m.hints.width.fixed() {
            e.left = false;
            e.right = false;
        }
        if m.hints.height.fixed() {
            e.top = false;
            e.bottom = false;
        }
        e
    }
    fn pointer_press(&mut self, e: ButtonPressEvent) -> R<()> {
        let Some(w) = self.client(e.event) else {
            return Ok(());
        };
        self.activate(w, true)?;
        let hit = self.hit.get(&w).copied().unwrap_or_default();
        let inside = |r: FrameRect| {
            i32::from(e.event_x) >= r.left
                && i32::from(e.event_x) < r.right
                && i32::from(e.event_y) >= r.top
                && i32::from(e.event_y) < r.bottom
        };
        if hit.min.is_some_and(inside) {
            self.minimize(w)?;
            self.last_title = None;
            return Ok(());
        }
        if hit.max.is_some_and(inside) {
            self.maximize(w, None)?;
            self.last_title = None;
            return Ok(());
        }
        if hit.sys.is_some_and(inside) {
            if self
                .last_sys
                .is_some_and(|(id, t)| id == w && e.time.wrapping_sub(t) < 500)
            {
                self.cooperative_close(w, e.time)?;
                self.last_sys = None;
            } else {
                self.last_sys = Some((w, e.time));
            }
            return Ok(());
        }
        let Some(m) = self.known.get(&w).copied() else {
            return Ok(());
        };
        if hit.caption.is_some_and(inside) {
            if self.last_title.is_some_and(|(id, t, x, y)| {
                id == w
                    && e.time.wrapping_sub(t) < 500
                    && (i32::from(x) - i32::from(e.root_x)).abs() <= 4
                    && (i32::from(y) - i32::from(e.root_y)).abs() <= 4
            }) {
                self.last_title = None;
                self.maximize(w, None)?;
                return Ok(());
            }
            self.last_title = Some((w, e.time, e.root_x, e.root_y));
            if m.restore.is_none() {
                self.drag = Some(Drag {
                    client: w,
                    x: e.root_x,
                    y: e.root_y,
                    old: m.geometry(),
                    kind: DragKind::Move,
                });
            }
        } else if m.restore.is_none() {
            let edges = self.resize_edges(m, e.event_x, e.event_y);
            if edges.has() {
                self.last_title = None;
                self.drag = Some(Drag {
                    client: w,
                    x: e.root_x,
                    y: e.root_y,
                    old: m.geometry(),
                    kind: DragKind::Resize(edges),
                });
            }
        }
        Ok(())
    }
    fn pointer_motion(&mut self, e: MotionNotifyEvent) -> R<()> {
        let Some(d) = self.drag else { return Ok(()) };
        let Some(mut m) = self.known.get(&d.client).copied() else {
            return Ok(());
        };
        if m.minimized || m.restore.is_some() {
            return Ok(());
        }
        let dx = i32::from(e.root_x) - i32::from(d.x);
        let dy = i32::from(e.root_y) - i32::from(d.y);
        if dx.abs() > 4 || dy.abs() > 4 {
            self.last_title = None;
        }
        let g = d.old;
        match d.kind {
            DragKind::Move => {
                m.x = (g.x + dx).clamp(-15000, 15000);
                m.y = (g.y + dy).clamp(-15000, 15000);
                tolerant(
                    self.c
                        .configure_window(m.frame, &ConfigureWindowAux::new().x(m.x).y(m.y))?
                        .check(),
                )?;
                self.known.insert(m.client, m);
                self.notify(m)?;
            }
            DragKind::Resize(edges) => {
                let mut new = g;
                if edges.left {
                    let w = i32::from(m.hints.width.constrain(i32::from(g.w) - dx));
                    new.x = g.x + i32::from(g.w) - w;
                    new.w = w as u16;
                } else if edges.right {
                    new.w = m.hints.width.constrain(i32::from(g.w) + dx);
                }
                if edges.top {
                    let h = i32::from(m.hints.height.constrain(i32::from(g.h) - dy));
                    new.y = g.y + i32::from(g.h) - h;
                    new.h = h as u16;
                } else if edges.bottom {
                    new.h = m.hints.height.constrain(i32::from(g.h) + dy);
                }
                m.set_geometry(new);
                self.apply_geometry(m, None)?;
            }
        }
        Ok(())
    }
    fn net_state_request(&mut self, e: ClientMessageEvent) -> R<()> {
        let Some(m) = self.known.get(&e.window).copied() else {
            return Ok(());
        };
        let data = e.data.as_data32();
        let wants = |current: bool| match data[0] {
            0 => Some(false),
            1 => Some(true),
            2 => Some(!current),
            _ => None,
        };
        if data[1..3].contains(&self.atoms.hidden) {
            if let Some(on) = wants(m.minimized) {
                if on {
                    self.minimize(m.client)?;
                } else {
                    self.activate(m.client, true)?;
                }
            }
        }
        if data[1..3].contains(&self.atoms.max_h) || data[1..3].contains(&self.atoms.max_v) {
            if let Some(on) = wants(m.restore.is_some()) {
                self.maximize(m.client, Some(on))?;
            }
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
                    self.activate(e.window, true)?;
                }
                Event::ConfigureRequest(e) => self.configure(e)?,
                Event::Expose(e) if e.count == 0 => {
                    if e.window == self.shelf.window {
                        self.draw_shelf()?;
                    } else if let Some(w) = self.client(e.window) {
                        self.draw(w)?;
                    }
                }
                Event::PropertyNotify(e) if e.atom == u32::from(AtomEnum::WM_NAME) => {
                    self.draw(e.window)?;
                    if self.known.get(&e.window).is_some_and(|m| m.minimized) {
                        self.draw_shelf()?;
                    }
                }
                Event::PropertyNotify(e)
                    if e.atom == u32::from(AtomEnum::WM_NORMAL_HINTS)
                        && self.known.contains_key(&e.window) =>
                {
                    self.update_hints(e.window)?;
                }
                Event::ConfigureNotify(e) if e.window == self.root => {
                    self.sync_shelf()?;
                }
                Event::ButtonPress(e) if e.event == self.shelf.window => {
                    self.shelf_press(e)?;
                }
                Event::ButtonPress(e) if self.known.contains_key(&e.event) => {
                    let result = self.activate(e.event, true);
                    // Replay even if the client disappears during activation.
                    self.c
                        .allow_events(Allow::REPLAY_POINTER, e.time)?
                        .check()?;
                    result?;
                }
                Event::ButtonPress(e) if e.detail == 1 => self.pointer_press(e)?,
                Event::ButtonRelease(_) => self.drag = None,
                Event::MotionNotify(e) => self.pointer_motion(e)?,
                Event::KeyPress(e) => {
                    if let Some(action) = self.hotkeys.action(e.detail, u16::from(e.state)) {
                        self.handle_action(action, e.time)?;
                    }
                }
                Event::PropertyNotify(e)
                    if e.window == self.root && e.atom == self.atoms.reload =>
                {
                    self.reload_bindings()
                }
                Event::MappingNotify(_) => self.reload_bindings(),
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
                Event::ClientMessage(e)
                    if e.type_ == self.atoms.change_state
                        && e.format == 32
                        && e.data.as_data32()[0] == 3 =>
                {
                    self.minimize(e.window)?
                }
                Event::ClientMessage(e) if e.type_ == self.atoms.net_state && e.format == 32 => {
                    self.net_state_request(e)?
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
