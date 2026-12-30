//! Native calls into the separately compiled original USER/GDI functions.
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CString};
use win31_linux::win16_user_gdi::*;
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
    GDI.with_borrow_mut(|s| i32::from(s.as_mut().is_some_and(|s| s.host.delete_object(h).is_ok())))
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
