use std::error::Error;
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, PropMode},
    wrapper::ConnectionExt as _,
};

/// ICCCM size limits for classic native controls; both WinUI and other WMs
/// may use these hints. They are advisory, so drawing still handles raw events.
pub fn set(
    c: &impl Connection,
    window: u32,
    min: (u16, u16),
    max: (u16, u16),
) -> Result<(), Box<dyn Error>> {
    let normal = c.intern_atom(false, b"WM_NORMAL_HINTS")?.reply()?.atom;
    let kind = c.intern_atom(false, b"WM_SIZE_HINTS")?.reply()?.atom;
    let mut values = [0u32; 18];
    values[0] = (1 << 4) | (1 << 5); // PMinSize | PMaxSize
    values[5] = min.0.into();
    values[6] = min.1.into();
    values[7] = max.0.into();
    values[8] = max.1.into();
    c.change_property32(PropMode::REPLACE, window, normal, kind, &values)?
        .check()?;
    Ok(())
}
