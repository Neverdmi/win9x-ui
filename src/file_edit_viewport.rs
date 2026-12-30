//! X11 client size constraints shared by resizable document/file windows.
use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, PropMode},
    wrapper::ConnectionExt as _,
};
pub fn hints(
    c: &impl Connection,
    window: u32,
    min: (u16, u16),
    max: Option<(u16, u16)>,
) -> Result<(), Box<dyn std::error::Error>> {
    // ICCCM XSizeHints (32-bit wire values), PMinSize and optional PMaxSize.
    let mut v = [0u32; 18];
    v[0] = 1 << 4;
    v[5] = min.0.into();
    v[6] = min.1.into();
    if let Some((w, h)) = max {
        v[0] |= 1 << 5;
        v[7] = w.into();
        v[8] = h.into();
    }
    c.change_property32(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NORMAL_HINTS,
        AtomEnum::WM_SIZE_HINTS,
        &v,
    )?
    .check()?;
    Ok(())
}
