//! Local X11 view of a Program Manager group. The original functions determine
//! positions, hit testing, selection order, and invalidation.
#[path = "../progman_group.rs"]
mod progman_group;
use progman_group::{
    self as pm, GroupFile, GroupFileItem, GroupLayout, IconImage, Metrics, Point, Rect,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    error::Error,
};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::*;
use x11rb::protocol::{ErrorKind, Event};
use x11rb::wrapper::ConnectionExt as _;

type R<T> = Result<T, Box<dyn Error>>;
fn fixture() -> GroupFile {
    GroupFile {
        title: "Original group host proof".into(),
        items: (0..5)
            .map(|id| GroupFileItem {
                id,
                point: Point { x: -1, y: 0 },
                name: format!("Example {id}"),
                command: String::new(),
                icon_path: String::new(),
            })
            .collect(),
    }
}
fn xrect(r: Rect) -> Rectangle {
    Rectangle {
        x: r.left as i16,
        y: r.top as i16,
        width: r.width().max(0) as u16,
        height: r.height().max(0) as u16,
    }
}
fn paint(conn: &impl Connection, win: u32, gc: u32, pixel: u32, r: Rect) -> R<()> {
    conn.change_gc(gc, &ChangeGCAux::new().foreground(pixel))?;
    conn.poly_fill_rectangle(win, gc, &[xrect(r)])?;
    Ok(())
}
fn label(conn: &impl Connection, win: u32, gc: u32, pixel: u32, x: i32, y: i32, s: &str) -> R<()> {
    conn.change_gc(gc, &ChangeGCAux::new().foreground(pixel))?;
    let encoded: Vec<u8> = s
        .chars()
        .take(255)
        .map(|c| if c as u32 <= 255 { c as u8 } else { b'?' })
        .collect();
    conn.image_text8(win, gc, x as i16, y as i16, &encoded)?;
    Ok(())
}
fn raster(
    conn: &impl Connection,
    win: u32,
    gc: u32,
    cmap: u32,
    icon: &IconImage,
    r: Rect,
    colors: &mut BTreeMap<[u8; 3], u32>,
) -> R<()> {
    let mut runs = BTreeMap::<u32, Vec<Rectangle>>::new();
    for y in 0..icon.height {
        let mut x = 0;
        while x < icon.width {
            let rgb = icon.rgb(x, y, [255; 3]);
            let px = if let Some(v) = colors.get(&rgb) {
                *v
            } else {
                let a = conn
                    .alloc_color(
                        cmap,
                        rgb[0] as u16 * 257,
                        rgb[1] as u16 * 257,
                        rgb[2] as u16 * 257,
                    )?
                    .reply()?
                    .pixel;
                colors.insert(rgb, a);
                a
            };
            let mut end = x + 1;
            while end < icon.width && icon.rgb(end, y, [255; 3]) == rgb {
                end += 1;
            }
            runs.entry(px).or_default().push(Rectangle {
                x: (r.left + x as i32) as i16,
                y: (r.top + y as i32) as i16,
                width: (end - x) as u16,
                height: 1,
            });
            x = end;
        }
    }
    for (pixel, rects) in runs {
        conn.change_gc(gc, &ChangeGCAux::new().foreground(pixel))?;
        conn.poly_fill_rectangle(win, gc, &rects)?;
    }
    Ok(())
}

struct MenuHost {
    state: win31_linux::model::State,
    ids: win31_linux::abi::Defines,
    launches: pm::LaunchMap,
    hover: Option<(i16, i16)>,
}
fn launch(map: &pm::LaunchMap, id: u16, menu: bool) {
    match map.launch(id) {
        Ok(Some(mut child)) => {
            println!(
                "{} id={id} pid={}",
                if menu {
                    "ORIGINAL_PROGMAN_MENU_LAUNCHED"
                } else {
                    "ORIGINAL_PROGMAN_LAUNCHED"
                },
                child.id()
            );
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Ok(None) => println!("No explicitly mapped native command id={id}"),
        Err(err) => eprintln!("Native launch failed: {err}"),
    }
}
fn shift_y(mut r: Rect, dy: i32) -> Rect {
    r.top += dy;
    r.bottom += dy;
    r
}
fn menu_rect(r: win31_linux::model::Rect) -> Rect {
    Rect::new(
        r.x as i32,
        r.y as i32,
        r.x as i32 + r.w as i32,
        r.y as i32 + r.h as i32,
    )
}
fn draw_menu(
    conn: &impl Connection,
    win: u32,
    gc: u32,
    menu: &MenuHost,
    width: i32,
    colors: (u32, u32, u32, u32, u32),
    group_title: &str,
) -> R<()> {
    let (black, grey, disabled, blue, white) = colors;
    conn.change_gc(gc, &ChangeGCAux::new().background(grey))?;
    let bar = win31_linux::model::BAR_H as i32;
    paint(conn, win, gc, grey, Rect::new(0, 0, width, bar + 20))?;
    for row in menu.state.bars() {
        let r = menu_rect(row.area);
        label(conn, win, gc, black, r.left + 9, r.top + 18, &row.label)?;
    }
    paint(conn, win, gc, black, Rect::new(0, bar, width, bar + 1))?;
    label(conn, win, gc, black, 6, bar + 14, group_title)?;
    paint(
        conn,
        win,
        gc,
        black,
        Rect::new(0, bar + 19, width, bar + 20),
    )?;
    // Popups are drawn last, above the native group viewport.
    for panel in menu.state.panels() {
        for row in panel {
            let r = menu_rect(row.area);
            let highlighted =
                row.enabled && menu.hover.is_some_and(|(x, y)| row.area.contains(x, y));
            let bg = if highlighted { blue } else { grey };
            paint(conn, win, gc, bg, r)?;
            conn.change_gc(gc, &ChangeGCAux::new().background(bg))?;
            if row.separator {
                paint(
                    conn,
                    win,
                    gc,
                    disabled,
                    Rect::new(r.left + 4, r.top + 3, r.right - 4, r.top + 4),
                )?;
            } else {
                label(
                    conn,
                    win,
                    gc,
                    if highlighted {
                        white
                    } else if row.enabled {
                        black
                    } else {
                        disabled
                    },
                    r.left + 7,
                    r.top + 16,
                    &row.label,
                )?;
                if row.submenu {
                    label(
                        conn,
                        win,
                        gc,
                        if highlighted { white } else { black },
                        r.right - 12,
                        r.top + 16,
                        ">",
                    )?;
                }
            }
        }
    }
    Ok(())
}
fn nearest_item(items: &[pm::ItemInfo], (dx, dy): (i32, i32)) -> Option<u16> {
    let first = items.first()?;
    items
        .iter()
        .skip(1)
        .filter_map(|item| {
            let x = item.icon.left - first.icon.left;
            let y = item.icon.top - first.icon.top;
            let along = x * dx + y * dy;
            let across = (x * dy - y * dx).abs();
            (along > 0).then_some((i64::from(along) + 3 * i64::from(across), item.id))
        })
        .min()
        .map(|(_, id)| id)
}

const SCROLLBAR: i32 = 15;
fn content_bottom(group: &GroupLayout) -> i32 {
    group
        .positions()
        .iter()
        .map(|i| i.icon.bottom.max(i.title_rect.bottom) + 4)
        .max()
        .unwrap_or(0)
}
fn scroll_limit(group: &GroupLayout, size: (i32, i32), top: i32) -> i32 {
    (content_bottom(group) - (size.1 - top).max(1)).max(0)
}
fn relayout(
    file: &GroupFile,
    base: Metrics,
    size: (i32, i32),
    top: i32,
    selected: Option<u16>,
) -> R<GroupLayout> {
    let mut metrics = Metrics {
        width: size.0.clamp(100, 4096),
        height: (size.1 - top).clamp(100, 4096),
        ..base
    };
    let mut group = GroupLayout::from_file(file, metrics)?;
    if scroll_limit(&group, size, top) > 0 {
        metrics.width = (size.0 - SCROLLBAR).clamp(100, 4096);
        group = GroupLayout::from_file(file, metrics)?;
    }
    if let Some(id) = selected {
        group.select(id)?;
    }
    Ok(group)
}
fn reveal_selected(group: &GroupLayout, size: (i32, i32), top: i32, scroll: &mut i32) {
    if let Some(item) = group.positions().first() {
        let height = (size.1 - top).max(1);
        if item.icon.top < *scroll {
            *scroll = item.icon.top;
        }
        if item.title_rect.bottom > *scroll + height {
            *scroll = item.title_rect.bottom - height;
        }
        *scroll = (*scroll).clamp(0, scroll_limit(group, size, top));
    }
}

struct GroupArgs {
    file: GroupFile,
    icon: IconImage,
    icons: BTreeMap<u16, IconImage>,
    smoke: bool,
    launches: pm::LaunchMap,
    menu: Option<MenuHost>,
    position: (i16, i16),
}

type Handler<'a> = Box<dyn FnMut(Event) -> R<bool> + 'a>;

fn setup_group<'a>(
    args: GroupArgs,
    conn: &'a x11rb::rust_connection::RustConnection,
    screen_no: usize,
    font: u32,
    fm: &QueryFontReply,
    colors: &'a RefCell<BTreeMap<[u8; 3], u32>>,
) -> R<Option<(u32, Handler<'a>)>> {
    let GroupArgs {
        file,
        icon,
        icons,
        smoke,
        launches,
        mut menu,
        position,
    } = args;
    let screen = &conn.setup().roots[screen_no];
    let win = conn.generate_id()?;
    let gc = conn.generate_id()?;
    let font_ascent = fm.font_ascent;
    let metrics = Metrics {
        icon_w: icon.width as i32,
        icon_h: icon.height as i32,
        glyph_w: i32::from(fm.max_bounds.character_width),
        line_h: i32::from(fm.font_ascent + fm.font_descent),
        ..Metrics::default()
    };
    let mut group = GroupLayout::from_file(&file, metrics)?;
    let group_y = if menu.is_some() {
        win31_linux::model::BAR_H as i32 + 20
    } else {
        0
    };
    let window_title = if menu.is_some() {
        format!("Program Manager - {}", file.title)
    } else {
        file.title.clone()
    };
    let black = screen.black_pixel;
    let white = screen.white_pixel;
    let blue = conn
        .alloc_color(screen.default_colormap, 0, 0, 0x8888)?
        .reply()?
        .pixel;
    let grey = conn
        .alloc_color(screen.default_colormap, 0xc0c0, 0xc0c0, 0xc0c0)?
        .reply()?
        .pixel;
    let disabled = conn
        .alloc_color(screen.default_colormap, 0x7777, 0x7777, 0x7777)?
        .reply()?
        .pixel;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        screen.root,
        position.0,
        position.1,
        metrics.width as u16,
        (metrics.height + group_y) as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(white).event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS
                | EventMask::POINTER_MOTION
                | EventMask::FOCUS_CHANGE
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    let protocol = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    conn.change_property32(PropMode::REPLACE, win, protocol, AtomEnum::ATOM, &[delete])?
        .check()?;
    conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        window_title.as_bytes(),
    )?
    .check()?;
    conn.create_gc(
        gc,
        win,
        &CreateGCAux::new()
            .font(font)
            .foreground(black)
            .background(white),
    )?
    .check()?;
    let normal = conn.intern_atom(false, b"WM_NORMAL_HINTS")?.reply()?.atom;
    let size_hints = conn.intern_atom(false, b"WM_SIZE_HINTS")?.reply()?.atom;
    let mut hints = [0u32; 18];
    hints[0] = 1 << 4; // PMinSize
    let menu_extent = menu
        .as_ref()
        .map(|m| m.state.minimum_extent())
        .unwrap_or((0, 0));
    hints[5] = u32::from(menu_extent.0).max(220);
    hints[6] = u32::from(menu_extent.1).max((group_y + 100) as u32);
    conn.change_property32(PropMode::REPLACE, win, normal, size_hints, &hints)?
        .check()?;
    conn.map_window(win)?.check()?;
    conn.flush()?;
    let mut size = (metrics.width, metrics.height + group_y);
    let mut scroll = 0i32;
    let icon_shape = (icon.width, icon.height, icons.len());
    let title = file.title.clone();
    let redraw = move |group: &GroupLayout,
                       size: (i32, i32),
                       menu: Option<&MenuHost>,
                       scroll: i32|
          -> R<()> {
        paint(conn, win, gc, white, Rect::new(0, 0, size.0, size.1))?;
        let limit = scroll_limit(group, size, group_y);
        let viewport = Rect::new(
            0,
            group_y,
            if limit > 0 {
                size.0 - SCROLLBAR
            } else {
                size.0
            },
            size.1,
        );
        conn.set_clip_rectangles(ClipOrdering::UNSORTED, gc, 0, 0, &[xrect(viewport)])?;
        for (index, item) in group.positions().iter().enumerate().rev() {
            let icon_rect = shift_y(item.icon, group_y - scroll);
            let title_rect = shift_y(item.title_rect, group_y - scroll);
            if icon_rect.intersection(viewport).is_none()
                && title_rect.intersection(viewport).is_none()
            {
                continue;
            }
            raster(
                conn,
                win,
                gc,
                screen.default_colormap,
                icons.get(&item.id).unwrap_or(&icon),
                icon_rect,
                &mut colors.borrow_mut(),
            )?;
            let chosen = index == 0;
            let bg = if chosen { blue } else { white };
            let fg = if chosen { white } else { black };
            paint(conn, win, gc, bg, title_rect)?;
            conn.change_gc(gc, &ChangeGCAux::new().background(bg))?;
            let max = ((metrics.cell_w - 2 * metrics.padding) / metrics.glyph_w).max(1) as usize;
            for (line, s) in pm::title_lines(&item.name, max, metrics.wrap)
                .iter()
                .enumerate()
            {
                let width = s.chars().count() as i32 * metrics.glyph_w;
                label(
                    conn,
                    win,
                    gc,
                    fg,
                    title_rect.left + (title_rect.width() - width) / 2,
                    title_rect.top
                        + metrics.border
                        + i32::from(font_ascent)
                        + line as i32 * metrics.line_h,
                    s,
                )?;
            }
        }
        conn.change_gc(gc, &ChangeGCAux::new().clip_mask(0u32))?;
        if limit > 0 {
            let x = size.0 - SCROLLBAR;
            let height = (size.1 - group_y).max(1);
            let thumb = ((height as i64 * height as i64) / i64::from(height + limit))
                .clamp(12i64.min(i64::from(height)), i64::from(height))
                as i32;
            let y =
                group_y + (i64::from(height - thumb) * i64::from(scroll) / i64::from(limit)) as i32;
            paint(conn, win, gc, grey, Rect::new(x, group_y, size.0, size.1))?;
            paint(
                conn,
                win,
                gc,
                disabled,
                Rect::new(x, group_y, x + 1, size.1),
            )?;
            paint(
                conn,
                win,
                gc,
                white,
                Rect::new(x + 2, y, x + SCROLLBAR - 1, y + thumb),
            )?;
            paint(
                conn,
                win,
                gc,
                grey,
                Rect::new(x + 3, y + 1, x + SCROLLBAR - 2, y + thumb - 1),
            )?;
            paint(
                conn,
                win,
                gc,
                black,
                Rect::new(x + 2, y + thumb - 1, x + SCROLLBAR - 1, y + thumb),
            )?;
        }
        if let Some(menu) = menu {
            draw_menu(
                conn,
                win,
                gc,
                menu,
                size.0,
                (black, grey, disabled, blue, white),
                &title,
            )?;
        }
        conn.flush()?;
        Ok(())
    };
    redraw(&group, size, menu.as_ref(), scroll)?;
    if smoke {
        let order = group.positions();
        if let Some(last) = order.last() {
            let point = Point {
                x: last.icon.left + 1,
                y: last.icon.top + 1,
            };
            let selected = group.hit(point).ok_or("original hit test missed")?;
            group.select(selected)?;
            assert_eq!(group.positions()[0].id, selected);
        }
        redraw(&group, size, menu.as_ref(), scroll)?;
        let g = conn.get_geometry(win)?.reply()?;
        println!(
            "ORIGINAL_PROGMAN_X11_GROUP_OK items={} geometry={}x{} icon={}x{} custom_icons={}",
            group.positions().len(),
            g.width,
            g.height,
            icon_shape.0,
            icon_shape.1,
            icon_shape.2
        );
        conn.destroy_window(win)?.check()?;
        conn.free_gc(gc)?.check()?;
        return Ok(None);
    }
    let mut last_click: Option<(u16, u32)> = None;
    let handler: Handler<'_> = Box::new(move |event| {
        match event {
            Event::Expose(e) if e.count == 0 => redraw(&group, size, menu.as_ref(), scroll)?,
            Event::ConfigureNotify(e) => {
                let new_size = (e.width as i32, e.height as i32);
                if size != new_size {
                    let selected = group.positions().first().map(|i| i.id);
                    size = new_size;
                    group = relayout(&file, metrics, size, group_y, selected)?;
                    scroll = scroll.clamp(0, scroll_limit(&group, size, group_y));
                    reveal_selected(&group, size, group_y, &mut scroll);
                    last_click = None;
                    redraw(&group, size, menu.as_ref(), scroll)?;
                }
            }
            Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                if i32::from(e.event_y) >= group_y
                    && !menu.as_ref().is_some_and(|m| m.state.is_open())
                {
                    let delta = if e.detail == 4 {
                        -metrics.cell_h
                    } else {
                        metrics.cell_h
                    };
                    scroll = (scroll + delta).clamp(0, scroll_limit(&group, size, group_y));
                    redraw(&group, size, menu.as_ref(), scroll)?;
                }
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(m) = menu.as_mut() {
                    if m.state.is_open() || (e.event_y as i32) < group_y {
                        last_click = None;
                        if let win31_linux::model::Action::Command(symbol) =
                            m.state.click(e.event_x, e.event_y)
                        {
                            let id = m.ids.resolve(&symbol);
                            println!("ORIGINAL_PROGMAN_MENU_COMMAND {symbol} id={id:?}");
                            if symbol == "IDM_OPEN" {
                                if let Some(item) = group.positions().first() {
                                    launch(&launches, item.id, false);
                                }
                            } else if let Some(id) = id {
                                launch(&m.launches, id, true);
                            }
                        }
                        redraw(&group, size, menu.as_ref(), scroll)?;
                        return Ok(true);
                    }
                }
                let limit = scroll_limit(&group, size, group_y);
                if limit > 0 && i32::from(e.event_x) >= size.0 - SCROLLBAR {
                    let height = (size.1 - group_y).max(1);
                    scroll = (i64::from((i32::from(e.event_y) - group_y).clamp(0, height))
                        * i64::from(limit)
                        / i64::from(height)) as i32;
                    last_click = None;
                    redraw(&group, size, menu.as_ref(), scroll)?;
                    return Ok(true);
                }
                if let Some(id) = group.hit(Point {
                    x: e.event_x as i32,
                    y: e.event_y as i32 - group_y + scroll,
                }) {
                    group.select(id)?;
                    println!(
                        "ORIGINAL_PROGMAN_SELECTED id={id} damage={}",
                        group.damage().len()
                    );
                    redraw(&group, size, menu.as_ref(), scroll)?;
                    let double = last_click
                        .map(|(last, t)| last == id && e.time.wrapping_sub(t) <= 400)
                        .unwrap_or(false);
                    if double {
                        last_click = None;
                        launch(&launches, id, false);
                    } else {
                        last_click = Some((id, e.time));
                    }
                } else {
                    last_click = None;
                }
            }
            Event::MotionNotify(e) => {
                if let Some(m) = menu.as_mut() {
                    if m.state.is_open() {
                        let pos = (e.event_x, e.event_y);
                        let menu_changed = m.state.hover(pos.0, pos.1);
                        if menu_changed || m.hover != Some(pos) {
                            let previous = m.hover;
                            m.hover = Some(pos);
                            // Redraw only when the highlighted row changes, not on every pixel.
                            let row_at = |p: Option<(i16, i16)>| {
                                p.and_then(|(x, y)| {
                                    m.state
                                        .panels()
                                        .iter()
                                        .flatten()
                                        .find(|r| r.enabled && r.area.contains(x, y))
                                        .map(|r| r.area)
                                })
                            };
                            if menu_changed || row_at(previous) != row_at(m.hover) {
                                redraw(&group, size, menu.as_ref(), scroll)?;
                            }
                        }
                    }
                }
            }
            Event::FocusOut(e) if e.mode == NotifyMode::NORMAL => {
                last_click = None;
                if let Some(m) = menu.as_mut() {
                    if m.state.is_open() {
                        m.state.close();
                        m.hover = None;
                        redraw(&group, size, menu.as_ref(), scroll)?;
                    }
                }
            }
            Event::KeyPress(e) => {
                let map = conn.get_keyboard_mapping(e.detail, 1)?.reply()?;
                if map.keysyms.contains(&0xff1b) {
                    if let Some(m) = menu.as_mut() {
                        if m.state.is_open() {
                            m.state.close();
                            m.hover = None;
                            redraw(&group, size, menu.as_ref(), scroll)?;
                            return Ok(true);
                        }
                    }
                    return Ok(true);
                }
                if menu.as_ref().is_some_and(|m| m.state.is_open()) {
                    return Ok(true);
                }
                if map.keysyms.contains(&0xff0d) || map.keysyms.contains(&0xff8d) {
                    if let Some(item) = group.positions().first() {
                        launch(&launches, item.id, false);
                    }
                } else if map.keysyms.contains(&0xff09) {
                    if e.state.contains(KeyButMask::SHIFT) {
                        if let Some(item) = group.positions().last() {
                            group.select(item.id)?;
                        }
                    } else {
                        group.rotate_selection();
                    }
                    reveal_selected(&group, size, group_y, &mut scroll);
                    redraw(&group, size, menu.as_ref(), scroll)?;
                } else if let Some(direction) = map.keysyms.iter().find_map(|k| match k {
                    0xff51 => Some((-1, 0)),
                    0xff52 => Some((0, -1)),
                    0xff53 => Some((1, 0)),
                    0xff54 => Some((0, 1)),
                    _ => None,
                }) {
                    let items = group.positions();
                    if let Some(id) = nearest_item(&items, direction) {
                        group.select(id)?;
                        reveal_selected(&group, size, group_y, &mut scroll);
                        redraw(&group, size, menu.as_ref(), scroll)?;
                    }
                }
            }
            Event::ClientMessage(e) if e.type_ == protocol && e.data.as_data32()[0] == delete => {
                // The client may have been destroyed after its close request.
                // A stale window error must not tear down its sibling groups.
                match conn.destroy_window(win)?.check() {
                    Ok(()) => {}
                    Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => {}
                    Err(e) => return Err(e.into()),
                }
                conn.free_gc(gc)?.check()?;
                return Ok(false);
            }
            Event::DestroyNotify(_) => {
                conn.free_gc(gc)?.check()?;
                return Ok(false);
            }
            Event::Error(e) => return Err(format!("X11 draw error: {e:?}").into()),
            _ => {}
        }
        Ok(true)
    });
    Ok(Some((win, handler)))
}

// All group windows share a single X connection/font and event loop.
// A closed group releases only its own resources; other group windows
// continue to receive events just as they did with separate processes.
fn gui(groups: Vec<GroupArgs>) -> R<()> {
    let (conn, screen_no) = x11rb::connect(None)?;
    let font = conn.generate_id()?;
    conn.open_font(font, b"fixed")?.check()?;
    let fm = conn.query_font(font)?.reply()?;
    // The classic icons mostly repeat the same 16-color palette.
    // Share resolved server pixels across all windows on this colormap.
    let colors = RefCell::new(BTreeMap::new());
    let mut windows = BTreeMap::new();
    let mut closed = BTreeSet::new();
    for args in groups {
        if let Some((id, handler)) = setup_group(args, &conn, screen_no, font, &fm, &colors)? {
            windows.insert(id, handler);
        }
    }
    // query_font contains the full glyph table; groups retain just metrics.
    drop(fm);
    conn.flush()?;
    while !windows.is_empty() {
        let event = conn.wait_for_event()?;
        let id = match &event {
            Event::Expose(e) => e.window,
            Event::ConfigureNotify(e) => e.window,
            Event::ButtonPress(e) => e.event,
            Event::MotionNotify(e) => e.event,
            Event::FocusOut(e) => e.event,
            Event::KeyPress(e) => e.event,
            Event::ClientMessage(e) => e.window,
            Event::DestroyNotify(e) => e.window,
            Event::Error(e)
                if matches!(e.error_kind, ErrorKind::Window | ErrorKind::Drawable)
                    && closed.contains(&e.bad_value) =>
            {
                // Unchecked draw requests racing a known window destruction.
                continue;
            }
            Event::Error(e) => return Err(format!("X11 draw error: {e:?}").into()),
            _ => continue,
        };
        if let Some(handler) = windows.get_mut(&id) {
            if !handler(event)? {
                windows.remove(&id);
                closed.insert(id);
            }
        }
    }
    Ok(())
}
fn read_icon(path: &std::path::Path) -> R<IconImage> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return Err("invalid icon file".into());
    }
    Ok(pm::parse_ico(&std::fs::read(path)?)?)
}
fn read_local_icons(
    file: &GroupFile,
    fallback: &IconImage,
    dir: &str,
) -> R<BTreeMap<u16, IconImage>> {
    let root = std::fs::canonicalize(dir)?;
    if !root.is_dir() {
        return Err("icon-root must be a directory".into());
    }
    let mut icons = BTreeMap::new();
    for item in &file.items {
        // Group metadata is not permission to read arbitrary paths. Only
        // explicit root-contained local ICO files can replace the fallback.
        let path = std::path::Path::new(&item.icon_path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        let Ok(resolved) = std::fs::canonicalize(path) else {
            continue;
        };
        if !resolved.starts_with(&root)
            || !resolved
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ico"))
        {
            continue;
        }
        if let Ok(icon) = read_icon(&resolved) {
            if icon.width == fallback.width && icon.height == fallback.height {
                icons.insert(item.id, icon);
            }
        }
    }
    Ok(icons)
}
fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        pm::proof()?;
        println!("RUST_PROGMAN_GROUP_PROOF_OK selection, icon placement, stacking and hit testing");
        return Ok(());
    }
    if args.len() == 2 && args[0] == "--inspect" {
        let file = pm::read_group(&args[1])?;
        let group = GroupLayout::from_file(&file, Metrics::default())?;
        for item in group.positions() {
            println!(
                "id={} icon={},{} {}x{} title={:?}",
                item.id,
                item.icon.left,
                item.icon.top,
                item.icon.width(),
                item.icon.height(),
                item.name
            );
        }
        return Ok(());
    }
    if args.first().is_some_and(|a| a == "--session-groups") {
        let mut rows = args[1..].iter();
        let mut groups = Vec::new();
        while let Some(count) = rows.next() {
            let n = count.parse::<usize>()?;
            if !(2..128).contains(&n) || groups.len() >= 32 {
                return Err("invalid group argument count".into());
            }
            let fields: Vec<String> = rows.by_ref().take(n).cloned().collect();
            if fields.len() != n {
                return Err("truncated group arguments".into());
            }
            let group = parse_group(&fields)?;
            if group.smoke {
                return Err("smoke is not a session group".into());
            }
            groups.push(group);
        }
        if groups.is_empty() {
            return Err("missing session group".into());
        }
        return gui(groups);
    }
    gui(vec![parse_group(&args)?])
}

fn parse_group(args: &[String]) -> R<GroupArgs> {
    if args.len() < 2 {
        return Err("usage: progman-group --proof | --inspect GROUP.GRP | GROUP.GRP DEFAULT.ICO [--smoke] [--launch-map FILE] [--icon-root DIR] [--menu RC --header H --menu-launch-map FILE] | --fixture DEFAULT.ICO [same options]".into());
    }
    let mut smoke = false;
    let mut launch_map = None;
    let mut icon_root = None;
    let mut menu_rc = None;
    let mut menu_header = None;
    let mut menu_launch = None;
    let mut position = None;
    let mut flags = args[2..].iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--smoke" if !smoke => smoke = true,
            "--position" if position.is_none() => {
                let v = flags.next().ok_or("missing position X,Y")?;
                let (x, y) = v.split_once(",").ok_or("invalid position")?;
                let p = (x.parse::<i16>()?, y.parse::<i16>()?);
                if !(0..=16000).contains(&p.0) || !(0..=16000).contains(&p.1) {
                    return Err("position outside bounded range".into());
                }
                position = Some(p);
            }
            "--launch-map" if launch_map.is_none() => {
                launch_map = Some(flags.next().ok_or("missing launch map file")?)
            }
            "--icon-root" if icon_root.is_none() => {
                icon_root = Some(flags.next().ok_or("missing icon root")?)
            }
            "--menu" if menu_rc.is_none() => {
                menu_rc = Some(flags.next().ok_or("missing menu RC file")?)
            }
            "--header" if menu_header.is_none() => {
                menu_header = Some(flags.next().ok_or("missing menu header file")?)
            }
            "--menu-launch-map" if menu_launch.is_none() => {
                menu_launch = Some(flags.next().ok_or("missing menu launch map")?)
            }
            _ => return Err("invalid option".into()),
        }
    }
    let file = if args[0] == "--fixture" {
        fixture()
    } else {
        pm::read_group(&args[0])?
    };
    let icon = read_icon(std::path::Path::new(&args[1]))?;
    let icons = if let Some(dir) = icon_root {
        read_local_icons(&file, &icon, dir)?
    } else {
        BTreeMap::new()
    };
    let launches = if let Some(map) = launch_map {
        pm::LaunchMap::read(map)?
    } else {
        pm::LaunchMap::default()
    };
    if launches
        .ids()
        .any(|id| !file.items.iter().any(|item| item.id == id))
    {
        return Err("launch target not present in group".into());
    }
    let menu = match (menu_rc, menu_header, menu_launch) {
        (None, None, None) => None,
        (Some(rc), Some(header), mapping) => {
            let menu = win31_linux::resource::read_menu(rc, "PROGMANMENU")?;
            let ids = win31_linux::abi::Defines::read(header)?;
            let launches = if let Some(path) = mapping {
                pm::LaunchMap::read(path)?
            } else {
                pm::LaunchMap::default()
            };
            fn command_ids(
                entries: &[win31_linux::resource::Entry],
                ids: &win31_linux::abi::Defines,
                out: &mut std::collections::BTreeSet<u16>,
            ) {
                use win31_linux::resource::Entry;
                for e in entries {
                    match e {
                        Entry::Popup { entries, .. } => command_ids(entries, ids, out),
                        Entry::Item {
                            command, enabled, ..
                        } => {
                            if *enabled {
                                if let Some(id) = ids.resolve(command) {
                                    out.insert(id);
                                }
                            }
                        }
                        Entry::Separator => {}
                    }
                }
            }
            let mut allowed = std::collections::BTreeSet::new();
            command_ids(&menu.entries, &ids, &mut allowed);
            if launches.ids().any(|id| !allowed.contains(&id)) {
                return Err("mapping is not an enabled resource menu command".into());
            }
            let mut menu = menu;
            fn disable_unmapped(
                entries: &mut [win31_linux::resource::Entry],
                ids: &win31_linux::abi::Defines,
                launches: &pm::LaunchMap,
            ) {
                use win31_linux::resource::Entry;
                for entry in entries {
                    match entry {
                        Entry::Popup { entries, .. } => disable_unmapped(entries, ids, launches),
                        Entry::Item {
                            command, enabled, ..
                        } => {
                            *enabled &= command == "IDM_OPEN"
                                || ids
                                    .resolve(command)
                                    .is_some_and(|id| launches.command(id).is_some());
                        }
                        Entry::Separator => {}
                    }
                }
            }
            disable_unmapped(&mut menu.entries, &ids, &launches);
            Some(MenuHost {
                state: win31_linux::model::State::new(menu),
                ids,
                launches,
                hover: None,
            })
        }
        _ => return Err("--menu and --header must be supplied together".into()),
    };
    Ok(GroupArgs {
        file,
        icon,
        icons,
        smoke,
        launches,
        menu,
        position: position.unwrap_or((0, 0)),
    })
}
