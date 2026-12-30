//! Independently implemented Rust dialog navigation and vector pen selection.
use win31_linux::win16_user_gdi::*;

pub fn mnemonic(label: &str, ch: u8, first: bool, prefix: bool) -> Result<u8, &'static str> {
    if !label.is_ascii() || !ch.is_ascii() || ch == 0 || label.contains('\0') || label.len() > 4096
    {
        return Err("ASCII non-NUL mnemonic input required");
    }
    let target = ch.to_ascii_lowercase();
    let mut visible = Vec::new();
    let mut explicit = false;
    let mut bytes = label.bytes().peekable();
    while let Some(c) = bytes.next() {
        if prefix && c == b'&' {
            if bytes.peek() == Some(&b'&') {
                bytes.next();
                visible.push(b'&');
            } else if let Some(marked) = bytes.next() {
                explicit |= marked.to_ascii_lowercase() == target;
                visible.push(marked);
            }
        } else {
            visible.push(c);
        }
    }
    if explicit {
        return Ok(1);
    }
    if first
        && visible
            .into_iter()
            .find(|c| !c.is_ascii_whitespace())
            .is_some_and(|c| c.to_ascii_lowercase() == target)
    {
        return Ok(128);
    }
    Ok(0)
}

pub fn tab_or_group(
    host: &mut UserHost,
    dlg: Handle,
    hwnd: Handle,
    previous: bool,
    group: bool,
) -> Result<Handle, HostError> {
    let children = host
        .children(dlg)
        .filter(|v| !v.is_empty())
        .ok_or(HostError::InvalidHandle)?;
    let at = if hwnd == NULL {
        None
    } else {
        let child = host.first_level_child(dlg, hwnd);
        Some(
            children
                .iter()
                .position(|&h| h == child)
                .ok_or(HostError::InvalidHandle)?,
        )
    };
    let (start, end) = if group {
        let index = at.unwrap_or(0);
        let start = (0..=index)
            .rev()
            .find(|&i| host.test_wf(children[i], WF_GROUP))
            .unwrap_or(0);
        let end = ((index + 1)..children.len())
            .find(|&i| host.test_wf(children[i], WF_GROUP))
            .unwrap_or(children.len());
        (start, end)
    } else {
        (0, children.len())
    };
    let n = end - start;
    let position = at
        .map(|i| i - start)
        .unwrap_or(if previous { 0 } else { n - 1 });
    for step in 1..=n {
        let index = if previous {
            (position + n - step) % n
        } else {
            (position + step) % n
        };
        let h = children[start + index];
        if host.test_wf(h, WF_VISIBLE)
            && !host.test_wf(h, WF_DISABLED)
            && (group || host.test_wf(h, WF_TABSTOP))
        {
            return Ok(h);
        }
    }
    Ok(NULL)
}

pub fn vector_pen(host: &mut GdiHost, dc: Handle) -> Result<Handle, HostError> {
    let (_, brush) = host.current_objects(dc).ok_or(HostError::InvalidHandle)?;
    let Some(Object::Brush { color }) = host.object(brush) else {
        return Err(HostError::WrongObjectType);
    };
    host.create_pen(0, 0, color)
}
