//! Bounded native host for Win16 USER/GDI calls. Handles are foreign ABI values,
//! never host pointers. A display backend can consume the raster or message queue.
use std::collections::{BTreeMap, VecDeque};

pub type Handle = u16;
pub const NULL: Handle = 0;
pub const WF_VISIBLE: u16 = 0x0710;
pub const WF_DISABLED: u16 = 0x0708;
pub const WF_GROUP: u16 = 0x0602;
pub const WF_TABSTOP: u16 = 0x0601;
const MAX_QUEUE: usize = 4096;
const MAX_PIXELS: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostError {
    InvalidHandle,
    WrongObjectType,
    Exhausted,
    SelectedObject,
    QueueFull,
    InvalidGeometry,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowFlags {
    pub visible: bool,
    pub disabled: bool,
    pub group: bool,
    pub tabstop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub parent: Handle,
    pub control_id: u16,
    pub title: String,
    pub flags: WindowFlags,
    children: Vec<Handle>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message {
    pub hwnd: Handle,
    pub message: u16,
    pub wparam: u16,
    pub lparam: u32,
}

#[derive(Default)]
struct Handles(u32);
impl Handles {
    fn issue(&mut self) -> Result<Handle, HostError> {
        self.0 = self.0.checked_add(1).ok_or(HostError::Exhausted)?;
        u16::try_from(self.0).map_err(|_| HostError::Exhausted)
    }
}

#[derive(Default)]
pub struct UserHost {
    handles: Handles,
    windows: BTreeMap<Handle, Window>,
    queue: VecDeque<Message>,
    focused: Handle,
}
impl UserHost {
    pub fn create_window(
        &mut self,
        parent: Handle,
        control_id: u16,
        title: impl Into<String>,
        flags: WindowFlags,
    ) -> Result<Handle, HostError> {
        if parent != NULL && !self.windows.contains_key(&parent) {
            return Err(HostError::InvalidHandle);
        }
        let h = self.handles.issue()?;
        self.windows.insert(
            h,
            Window {
                parent,
                control_id,
                title: title.into(),
                flags,
                children: Vec::new(),
            },
        );
        if parent != NULL {
            self.windows.get_mut(&parent).unwrap().children.push(h);
        }
        Ok(h)
    }
    pub fn window(&self, h: Handle) -> Option<&Window> {
        self.windows.get(&h)
    }
    pub fn children(&self, parent: Handle) -> Option<&[Handle]> {
        Some(&self.windows.get(&parent)?.children)
    }
    pub fn get_dlg_item(&self, parent: Handle, control_id: u16) -> Option<Handle> {
        self.children(parent)?
            .iter()
            .copied()
            .find(|h| self.windows[h].control_id == control_id)
    }
    pub fn set_flags(&mut self, h: Handle, flags: WindowFlags) -> Result<(), HostError> {
        self.windows
            .get_mut(&h)
            .ok_or(HostError::InvalidHandle)?
            .flags = flags;
        if self.focused == h && (!flags.visible || flags.disabled) {
            self.focused = NULL;
        }
        Ok(())
    }
    pub fn test_wf(&self, h: Handle, mask: u16) -> bool {
        self.windows.get(&h).is_some_and(|w| match mask {
            WF_VISIBLE => w.flags.visible,
            WF_DISABLED => w.flags.disabled,
            WF_GROUP => w.flags.group,
            WF_TABSTOP => w.flags.tabstop,
            _ => false,
        })
    }
    /// Descend only through an existing parent chain; return the direct child of dialog.
    pub fn first_level_child(&self, dlg: Handle, mut h: Handle) -> Handle {
        if dlg == NULL || h == NULL || h == dlg {
            return NULL;
        }
        while let Some(w) = self.windows.get(&h) {
            if w.parent == dlg {
                return h;
            }
            if w.parent == NULL {
                return NULL;
            }
            h = w.parent;
        }
        NULL
    }
    pub fn next_child(&self, parent: Handle, h: Handle, previous: bool) -> Handle {
        let Some(list) = self.children(parent) else {
            return NULL;
        };
        if list.is_empty() {
            return NULL;
        }
        if h == NULL {
            return if previous {
                *list.last().unwrap()
            } else {
                list[0]
            };
        }
        let Some(i) = list.iter().position(|&v| v == h) else {
            return NULL;
        };
        list[if previous {
            (i + list.len() - 1) % list.len()
        } else {
            (i + 1) % list.len()
        }]
    }
    pub fn set_focus(&mut self, h: Handle) -> Result<Handle, HostError> {
        if h != NULL && (!self.test_wf(h, WF_VISIBLE) || self.test_wf(h, WF_DISABLED)) {
            return Err(HostError::InvalidHandle);
        }
        Ok(std::mem::replace(&mut self.focused, h))
    }
    pub fn focus(&self) -> Handle {
        self.focused
    }
    pub fn post_message(&mut self, m: Message) -> Result<(), HostError> {
        if !self.windows.contains_key(&m.hwnd) {
            return Err(HostError::InvalidHandle);
        }
        if self.queue.len() >= MAX_QUEUE {
            return Err(HostError::QueueFull);
        }
        self.queue.push_back(m);
        Ok(())
    }
    pub fn next_message(&mut self) -> Option<Message> {
        self.queue.pop_front()
    }
    pub fn destroy_window(&mut self, h: Handle) -> Result<(), HostError> {
        let root = self.windows.get(&h).ok_or(HostError::InvalidHandle)?;
        let p = root.parent;
        let mut stack = vec![h];
        while let Some(id) = stack.pop() {
            let w = self.windows.remove(&id).unwrap();
            stack.extend(w.children);
            if self.focused == id {
                self.focused = NULL;
            }
        }
        if p != NULL {
            self.windows
                .get_mut(&p)
                .unwrap()
                .children
                .retain(|&v| v != h);
        }
        self.queue
            .retain(|msg| self.windows.contains_key(&msg.hwnd));
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorRef(pub u32);
impl ColorRef {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
    }
    pub fn xrgb8888(self) -> u32 {
        let c = self.0;
        ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Pen {
        style: u16,
        width: u16,
        color: ColorRef,
    },
    Brush {
        color: ColorRef,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn intersect(self, other: Self) -> Option<Self> {
        let r = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }
}
struct DeviceContext {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
    pen: Handle,
    brush: Handle,
    clip: Rect,
}
#[derive(Default)]
pub struct GdiHost {
    handles: Handles,
    objects: BTreeMap<Handle, Object>,
    dcs: BTreeMap<Handle, DeviceContext>,
}
impl GdiHost {
    pub fn create_pen(
        &mut self,
        style: u16,
        width: u16,
        color: ColorRef,
    ) -> Result<Handle, HostError> {
        if style != 0 {
            return Err(HostError::WrongObjectType);
        }
        self.create_obj(Object::Pen {
            style,
            width,
            color,
        })
    }
    pub fn create_brush(&mut self, color: ColorRef) -> Result<Handle, HostError> {
        self.create_obj(Object::Brush { color })
    }
    fn create_obj(&mut self, obj: Object) -> Result<Handle, HostError> {
        let h = self.handles.issue()?;
        self.objects.insert(h, obj);
        Ok(h)
    }
    pub fn object(&self, h: Handle) -> Option<Object> {
        self.objects.get(&h).copied()
    }
    pub fn create_dc(
        &mut self,
        width: u32,
        height: u32,
        pen: Handle,
        brush: Handle,
    ) -> Result<Handle, HostError> {
        if !matches!(self.object(pen), Some(Object::Pen { .. }))
            || !matches!(self.object(brush), Some(Object::Brush { .. }))
        {
            return Err(HostError::WrongObjectType);
        }
        let n = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n > 0 && n <= MAX_PIXELS)
            .ok_or(HostError::InvalidGeometry)?;
        if width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err(HostError::InvalidGeometry);
        }
        let h = self.handles.issue()?;
        self.dcs.insert(
            h,
            DeviceContext {
                width: width as usize,
                height: height as usize,
                pixels: vec![0; n],
                pen,
                brush,
                clip: Rect {
                    left: 0,
                    top: 0,
                    right: width as i32,
                    bottom: height as i32,
                },
            },
        );
        Ok(h)
    }
    pub fn current_objects(&self, dc: Handle) -> Option<(Handle, Handle)> {
        let d = self.dcs.get(&dc)?;
        Some((d.pen, d.brush))
    }
    pub fn select_object(&mut self, dc: Handle, h: Handle) -> Result<Handle, HostError> {
        let o = self.object(h).ok_or(HostError::InvalidHandle)?;
        let d = self.dcs.get_mut(&dc).ok_or(HostError::InvalidHandle)?;
        Ok(match o {
            Object::Pen { .. } => std::mem::replace(&mut d.pen, h),
            Object::Brush { .. } => std::mem::replace(&mut d.brush, h),
        })
    }
    pub fn delete_object(&mut self, h: Handle) -> Result<(), HostError> {
        if self.dcs.values().any(|d| d.pen == h || d.brush == h) {
            return Err(HostError::SelectedObject);
        }
        if self.objects.remove(&h).is_none() {
            return Err(HostError::InvalidHandle);
        }
        Ok(())
    }
    pub fn delete_dc(&mut self, h: Handle) -> Result<(), HostError> {
        self.dcs
            .remove(&h)
            .map(|_| ())
            .ok_or(HostError::InvalidHandle)
    }
    pub fn set_clip(&mut self, dc: Handle, rect: Rect) -> Result<(), HostError> {
        let d = self.dcs.get_mut(&dc).ok_or(HostError::InvalidHandle)?;
        d.clip = rect
            .intersect(Rect {
                left: 0,
                top: 0,
                right: d.width as i32,
                bottom: d.height as i32,
            })
            .unwrap_or(Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            });
        Ok(())
    }
    /// Solid rectangle: brush interior, selected solid pen border (0 width = 1 pixel).
    /// Native drawable uses XRGB8888. This is a host subset, not a Win16 display driver.
    pub fn rectangle(&mut self, dc: Handle, r: Rect) -> Result<(), HostError> {
        let (pen, brush) = self.current_objects(dc).ok_or(HostError::InvalidHandle)?;
        let Some(Object::Pen {
            width, color: pc, ..
        }) = self.object(pen)
        else {
            return Err(HostError::WrongObjectType);
        };
        let Some(Object::Brush { color: bc }) = self.object(brush) else {
            return Err(HostError::WrongObjectType);
        };
        let d = self.dcs.get_mut(&dc).unwrap();
        let Some(bounds) = r.intersect(d.clip) else {
            return Ok(());
        };
        let w = i64::from(width.max(1));
        for y in bounds.top..bounds.bottom {
            for x in bounds.left..bounds.right {
                let border = i64::from(x) - i64::from(r.left) < w
                    || i64::from(r.right) - i64::from(x) <= w
                    || i64::from(y) - i64::from(r.top) < w
                    || i64::from(r.bottom) - i64::from(y) <= w;
                d.pixels[y as usize * d.width + x as usize] =
                    if border { pc.xrgb8888() } else { bc.xrgb8888() };
            }
        }
        Ok(())
    }
    pub fn pixels(&self, dc: Handle) -> Option<&[u32]> {
        Some(&self.dcs.get(&dc)?.pixels)
    }
}

#[cfg(feature = "original-win16")]
pub mod original {
    //! Native calls into the separately compiled original USER/GDI functions.
    use super::*;
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void, CString};
    // The layout below is intentionally just the fields the selected GDI
    // function touches; actual Win16 segmented heap layouts are not emulated.
    #[repr(C)]
    struct Dctype {
        h_lbrush: u16,
    }
    #[repr(C)]
    struct BrushOverhead {
        lb_color: u32,
    }
    #[repr(C)]
    struct BrushBlock {
        overhead: BrushOverhead,
    }
    struct GdiContext {
        host: GdiHost,
        dc: Handle,
        brush: Handle,
        native_dc: Dctype,
        native_brush: BrushBlock,
    }
    thread_local! {
        static USER:RefCell<Option<UserHost>>=const {RefCell::new(None)};
        static GDI:RefCell<Option<GdiContext>>=const {RefCell::new(None)};
    }
    extern "C" {
        fn FindMnemChar(label: *mut c_char, ch: c_char, first: i32, prefix: i32) -> i32;
        fn IGetNextDlgTabItem(dlg: u16, hwnd: u16, previous: i32) -> u16;
        fn IGetNextDlgGroupItem(dlg: u16, hwnd: u16, previous: i32) -> u16;
        fn GetVectorPen(dc: u16) -> u16;
    }
    /// ASCII resource labels only. Return the original match classification.
    pub fn mnemonic(label: &str, ch: u8, first: bool, prefix: bool) -> Result<u8, &'static str> {
        if !label.is_ascii() || !ch.is_ascii() || ch == 0 || label.len() > 4096 {
            return Err("ASCII non-NUL mnemonic input required");
        }
        let text = CString::new(label).map_err(|_| "embedded NUL")?;
        // Routine only reads label bytes; it does not write through this pointer.
        let code = unsafe {
            FindMnemChar(
                text.as_ptr() as *mut c_char,
                ch as c_char,
                i32::from(first),
                i32::from(prefix),
            )
        };
        Ok(code as u8)
    }
    #[no_mangle]
    extern "C" fn win16_host_ansi_lower(value: *mut c_char) -> *mut c_char {
        let v = value as usize;
        if v <= 255 {
            (v as u8).to_ascii_lowercase() as usize as *mut c_char
        } else {
            value
        }
    }
    #[no_mangle]
    extern "C" fn win16_host_next_child(dlg: u16, h: u16) -> u16 {
        USER.with_borrow(|u| {
            u.as_ref()
                .map(|s| s.next_child(dlg, h, false))
                .unwrap_or(NULL)
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_prev_child(dlg: u16, h: u16) -> u16 {
        USER.with_borrow(|u| {
            u.as_ref()
                .map(|s| s.next_child(dlg, h, true))
                .unwrap_or(NULL)
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_first_level_child(dlg: u16, h: u16) -> u16 {
        USER.with_borrow(|u| {
            u.as_ref()
                .map(|s| s.first_level_child(dlg, h))
                .unwrap_or(NULL)
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_test_wf(h: u16, mask: u16) -> i32 {
        USER.with_borrow(|u| i32::from(u.as_ref().is_some_and(|s| s.test_wf(h, mask))))
    }

    /// Temporarily lend a native UserHost to an original dialog-navigation call.
    /// Foreign calls execute synchronously and only use the current thread state.
    pub fn tab_or_group(
        host: &mut UserHost,
        dlg: Handle,
        hwnd: Handle,
        previous: bool,
        group: bool,
    ) -> Result<Handle, HostError> {
        if host.children(dlg).is_none_or(|v| v.is_empty()) {
            return Err(HostError::InvalidHandle);
        }
        if hwnd != NULL && host.first_level_child(dlg, hwnd) == NULL {
            return Err(HostError::InvalidHandle);
        }
        if USER.with_borrow(|v| v.is_some()) {
            return Err(HostError::InvalidHandle);
        }
        USER.with_borrow_mut(|v| *v = Some(std::mem::take(host)));
        let result = unsafe {
            if group {
                IGetNextDlgGroupItem(dlg, hwnd, i32::from(previous))
            } else {
                IGetNextDlgTabItem(dlg, hwnd, i32::from(previous))
            }
        };
        *host = USER.with_borrow_mut(|v| v.take().unwrap());
        Ok(result)
    }
    #[no_mangle]
    extern "C" fn win16_host_lmh_to_p(h: u16) -> *mut c_void {
        GDI.with_borrow_mut(|s| {
            let Some(s) = s.as_mut() else {
                return std::ptr::null_mut();
            };
            if h == s.dc {
                (&mut s.native_dc as *mut Dctype).cast()
            } else if h == s.brush {
                (&mut s.native_brush as *mut BrushBlock).cast()
            } else {
                std::ptr::null_mut()
            }
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_create_pen(style: i16, width: i16, color: u32) -> u16 {
        if style < 0 || width < 0 {
            return NULL;
        }
        GDI.with_borrow_mut(|s| {
            s.as_mut()
                .and_then(|s| {
                    s.host
                        .create_pen(style as u16, width as u16, ColorRef(color))
                        .ok()
                })
                .unwrap_or(NULL)
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_select_object(dc: u16, h: u16) -> u16 {
        GDI.with_borrow_mut(|s| {
            s.as_mut()
                .and_then(|s| s.host.select_object(dc, h).ok())
                .unwrap_or(NULL)
        })
    }
    #[no_mangle]
    extern "C" fn win16_host_delete_object(h: u16) -> i32 {
        GDI.with_borrow_mut(|s| {
            i32::from(s.as_mut().is_some_and(|s| s.host.delete_object(h).is_ok()))
        })
    }
    /// Original GDI GetVectorPen: realize a zero-width pen with selected brush color;
    /// leave the DC's selected pen unchanged. The temporary bridge snapshots fields.
    pub fn vector_pen(host: &mut GdiHost, dc: Handle) -> Result<Handle, HostError> {
        let (_, brush) = host.current_objects(dc).ok_or(HostError::InvalidHandle)?;
        let Some(Object::Brush { color }) = host.object(brush) else {
            return Err(HostError::WrongObjectType);
        };
        if GDI.with_borrow(|v| v.is_some()) {
            return Err(HostError::InvalidHandle);
        }
        GDI.with_borrow_mut(|v| {
            *v = Some(GdiContext {
                host: std::mem::take(host),
                dc,
                brush,
                native_dc: Dctype { h_lbrush: brush },
                native_brush: BrushBlock {
                    overhead: BrushOverhead { lb_color: color.0 },
                },
            })
        });
        let result = unsafe { GetVectorPen(dc) };
        *host = GDI.with_borrow_mut(|v| v.take().unwrap().host);
        if result == NULL {
            Err(HostError::Exhausted)
        } else {
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtree_and_message_lifetime() {
        let mut u = UserHost::default();
        let root = u
            .create_window(NULL, 0, "dialog", WindowFlags::default())
            .unwrap();
        let flags = WindowFlags {
            visible: true,
            tabstop: true,
            ..Default::default()
        };
        let a = u.create_window(root, 1, "one", flags).unwrap();
        let b = u.create_window(a, 2, "nested", flags).unwrap();
        assert_eq!(u.first_level_child(root, b), a);
        assert_eq!(u.get_dlg_item(root, 1), Some(a));
        assert_eq!(u.next_child(root, a, true), a);
        u.set_focus(b).unwrap();
        u.post_message(Message {
            hwnd: b,
            message: 0x111,
            wparam: 2,
            lparam: 0,
        })
        .unwrap();
        u.destroy_window(a).unwrap();
        assert_eq!(u.focus(), NULL);
        assert!(u.next_message().is_none());
        assert!(u.window(b).is_none());
        let c = u.create_window(root, 3, "next", flags).unwrap();
        assert!(c > b);
    }
    #[test]
    fn selected_objects_and_raster_clip() {
        let mut g = GdiHost::default();
        let pen = g.create_pen(0, 0, ColorRef::rgb(255, 0, 0)).unwrap();
        let brush = g.create_brush(ColorRef::rgb(0, 255, 0)).unwrap();
        let dc = g.create_dc(5, 5, pen, brush).unwrap();
        assert_eq!(g.delete_object(brush), Err(HostError::SelectedObject));
        g.set_clip(
            dc,
            Rect {
                left: 1,
                top: 0,
                right: 5,
                bottom: 5,
            },
        )
        .unwrap();
        g.rectangle(
            dc,
            Rect {
                left: 0,
                top: 0,
                right: 5,
                bottom: 5,
            },
        )
        .unwrap();
        let p = g.pixels(dc).unwrap();
        assert_eq!(p[0], 0);
        assert_eq!(p[1], 0xff0000);
        assert_eq!(p[2 * 5 + 2], 0x00ff00);
        g.delete_dc(dc).unwrap();
        g.delete_object(brush).unwrap();
        g.delete_object(pen).unwrap();
    }
    #[test]
    fn rejects_invalid_dimensions_and_handles() {
        let mut g = GdiHost::default();
        let p = g.create_pen(0, 0, ColorRef(0)).unwrap();
        let b = g.create_brush(ColorRef(0)).unwrap();
        assert_eq!(
            g.create_dc(u32::MAX, u32::MAX, p, b),
            Err(HostError::InvalidGeometry)
        );
        assert_eq!(g.create_dc(1, 1, b, p), Err(HostError::WrongObjectType));
        assert_eq!(g.delete_object(NULL), Err(HostError::InvalidHandle));
    }
}

/// Dialog host layout derived from the caller's actual RC/DLG resource model.
/// Window handles and pixel rectangles are returned in resource order.
pub struct DialogHost {
    pub user: UserHost,
    pub dialog: Handle,
    pub controls: Vec<(Handle, Rect)>,
}
impl DialogHost {
    /// Base units are the measured average width and height of the selected
    /// dialog font (not arbitrary constant scaling).
    pub fn from_resource(
        resource: &crate::dialog::Dialog,
        base_units: (u16, u16),
        mut control_id: impl FnMut(&str) -> Option<u16>,
    ) -> Result<Self, HostError> {
        fn mul_div(v: i32, m: u16, d: i64) -> i32 {
            let n = i64::from(v) * i64::from(m);
            let rounded = (n.abs() + d / 2) / d;
            if n < 0 {
                -rounded as i32
            } else {
                rounded as i32
            }
        }
        if base_units.0 == 0 || base_units.1 == 0 {
            return Err(HostError::InvalidGeometry);
        }
        let mut user = UserHost::default();
        let dialog = user.create_window(
            NULL,
            0,
            &resource.caption,
            WindowFlags {
                visible: true,
                ..Default::default()
            },
        )?;
        let mut controls = Vec::with_capacity(resource.controls.len());
        for c in &resource.controls {
            let id = control_id(&c.id)
                .or_else(|| c.id.parse().ok())
                .ok_or(HostError::InvalidHandle)?;
            let flags = |name: &str, default: bool| {
                let mut result = default;
                for token in c.style.split('|').map(str::trim) {
                    if token == name {
                        result = true;
                    }
                    if let Some(rest) = token.strip_prefix("NOT ") {
                        if rest.trim() == name {
                            result = false;
                        }
                    }
                }
                result
            };
            let h = user.create_window(
                dialog,
                id,
                &c.label,
                WindowFlags {
                    visible: flags("WS_VISIBLE", true),
                    disabled: flags("WS_DISABLED", false),
                    group: flags("WS_GROUP", false),
                    tabstop: flags("WS_TABSTOP", false),
                },
            )?;
            let x = i32::from(c.rect.x);
            let y = i32::from(c.rect.y);
            let r = Rect {
                left: mul_div(x, base_units.0, 4),
                top: mul_div(y, base_units.1, 8),
                right: mul_div(x + i32::from(c.rect.w), base_units.0, 4),
                bottom: mul_div(y + i32::from(c.rect.h), base_units.1, 8),
            };
            controls.push((h, r));
        }
        Ok(Self {
            user,
            dialog,
            controls,
        })
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn resource_dialog_geometry_and_style_flags() {
        let d = crate::dialog::parse_dialog(
            "DEMO DIALOG 0,0,100,50\nCAPTION \"Fixture\"\nBEGIN\nCONTROL \"One\", ID_ONE, \"button\", WS_CHILD | WS_TABSTOP | WS_GROUP, 4,8,40,16\nCONTROL \"Two\", 2, \"button\", WS_CHILD | NOT WS_VISIBLE | WS_DISABLED, -2,0,20,8\nEND",
            "DEMO"
        ).unwrap();
        let h = DialogHost::from_resource(&d, (7, 13), |s| (s == "ID_ONE").then_some(10)).unwrap();
        let (a, r) = h.controls[0];
        assert_eq!(h.user.get_dlg_item(h.dialog, 10), Some(a));
        assert_eq!(
            r,
            Rect {
                left: 7,
                top: 13,
                right: 77,
                bottom: 39
            }
        );
        assert!(h.user.test_wf(a, WF_GROUP));
        assert!(h.user.test_wf(a, WF_TABSTOP));
        let (b, r) = h.controls[1];
        assert_eq!(r.left, -4);
        assert!(!h.user.test_wf(b, WF_VISIBLE));
        assert!(h.user.test_wf(b, WF_DISABLED));
        assert!(DialogHost::from_resource(&d, (0, 13), |_| Some(1)).is_err());
    }
}
