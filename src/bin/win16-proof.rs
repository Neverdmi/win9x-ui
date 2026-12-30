#[path = "../win16_user_gdi_original.rs"]
mod original;
use win31_linux::win16_user_gdi::{
    ColorRef, GdiHost, Handle, Object, Rect, UserHost, WindowFlags, NULL,
};

fn run() -> Result<(), String> {
    for (label, ch, first, prefix, expected) in [
        ("  &Open", b'o', false, true, 1),
        ("X && Y &Open", b'o', false, true, 1),
        ("&Open", b'p', true, true, 0),
        ("  Name", b'n', true, false, 128),
        ("Name", b'n', false, true, 0),
        ("X&&Y", b'y', false, true, 0),
    ] {
        let got = original::mnemonic(label, ch, first, prefix)?;
        if got != expected {
            return Err(format!(
                "original mnemonic returned {got}, expected {expected}"
            ));
        }
    }
    let mut u = UserHost::default();
    let dlg = u
        .create_window(NULL, 0, "fixture", WindowFlags::default())
        .unwrap();
    let flags = WindowFlags {
        visible: true,
        tabstop: true,
        ..Default::default()
    };
    let a = u
        .create_window(
            dlg,
            1,
            "First",
            WindowFlags {
                group: true,
                ..flags
            },
        )
        .unwrap();
    let b = u
        .create_window(
            dlg,
            2,
            "Disabled",
            WindowFlags {
                disabled: true,
                ..flags
            },
        )
        .unwrap();
    let c = u.create_window(dlg, 3, "Visible", flags).unwrap();
    let d = u
        .create_window(
            dlg,
            4,
            "Next group",
            WindowFlags {
                group: true,
                ..flags
            },
        )
        .unwrap();
    let e = u
        .create_window(
            dlg,
            5,
            "Hidden",
            WindowFlags {
                visible: false,
                ..flags
            },
        )
        .unwrap();
    let nested = u.create_window(a, 6, "Nested", flags).unwrap();
    let check = |host: &mut UserHost,
                 current: Handle,
                 prev: bool,
                 group: bool,
                 expected: Handle|
     -> Result<(), String> {
        let got = original::tab_or_group(host, dlg, current, prev, group)
            .map_err(|e| format!("{e:?}"))?;
        if got != expected {
            return Err(format!(
                "original navigation {current}/{prev}/{group}: {got}!={expected}"
            ));
        }
        Ok(())
    };
    check(&mut u, NULL, false, false, a)?;
    check(&mut u, NULL, true, false, d)?;
    check(&mut u, a, false, false, c)?;
    check(&mut u, c, true, false, a)?;
    check(&mut u, c, false, false, d)?;
    check(&mut u, d, false, false, a)?;
    check(&mut u, nested, false, false, c)?;
    check(&mut u, a, false, true, c)?;
    check(&mut u, c, false, true, a)?;
    check(&mut u, a, true, true, c)?;
    check(&mut u, c, true, true, a)?;
    check(&mut u, d, false, true, d)?;
    check(&mut u, d, true, true, d)?;
    assert_ne!(b, e);
    let mut g = GdiHost::default();
    let old = g.create_pen(0, 3, ColorRef::rgb(255, 0, 0)).unwrap();
    let color = ColorRef::rgb(1, 97, 224);
    let brush = g.create_brush(color).unwrap();
    let dc = g.create_dc(5, 5, old, brush).unwrap();
    let pen = original::vector_pen(&mut g, dc).map_err(|e| format!("{e:?}"))?;
    assert_ne!(pen, old);
    assert_eq!(
        g.object(pen),
        Some(Object::Pen {
            style: 0,
            width: 0,
            color
        })
    );
    assert_eq!(g.current_objects(dc), Some((old, brush)));
    assert_eq!(g.select_object(dc, pen).unwrap(), old);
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
    assert!(g
        .pixels(dc)
        .unwrap()
        .iter()
        .all(|&pixel| pixel == color.xrgb8888()));
    g.select_object(dc, old).unwrap();
    g.delete_object(pen).unwrap();
    g.delete_dc(dc).unwrap();
    g.delete_object(old).unwrap();
    g.delete_object(brush).unwrap();
    println!("ORIGINAL_USER_MNEMONIC_PASS 6 cases");
    println!("ORIGINAL_USER_DIALOG_NAVIGATION_PASS 13 cases");
    println!(
        "ORIGINAL_GDI_GET_VECTOR_PEN_PASS original selected pen restored, brush color in raster"
    );
    Ok(())
}
fn main() -> Result<(), String> {
    run()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        resource_probe(&args)?;
    }
    Ok(())
}

fn resource_probe(args: &[String]) -> Result<(), String> {
    use win31_linux::{abi::Defines, dialog::read_dialog, win16_user_gdi::DialogHost};
    if args.len() != 3 {
        return Err("optional: win16-proof PROGMAN.DLG RESOURCE PMDLG.H".into());
    }
    let dlg = read_dialog(&args[0], &args[1]).map_err(|e| e.to_string())?;
    let ids = Defines::read(&args[2]).map_err(|e| e.to_string())?;
    let mut h = DialogHost::from_resource(&dlg, (8, 16), |symbol| ids.resolve(symbol))
        .map_err(|e| format!("{e:?}"))?;
    // Enumerate all ASCII mnemonic letters from the external resource using
    // the original USER routine. Exercise native TAB directly on actual controls.
    let mut mnemonics = 0;
    for (hwnd, _) in &h.controls {
        let w = h.user.window(*hwnd).unwrap();
        if !w.flags.disabled && w.flags.visible && w.title.is_ascii() {
            for ch in b'a'..=b'z' {
                if original::mnemonic(&w.title, ch, false, true)? == 1 {
                    mnemonics += 1;
                }
            }
        }
    }
    let tab = original::tab_or_group(&mut h.user, h.dialog, NULL, false, false)
        .map_err(|e| format!("{e:?}"))?;
    let w = h
        .user
        .window(tab)
        .ok_or("original tab returned no resource control")?;
    if !w.flags.tabstop || !w.flags.visible || w.flags.disabled {
        return Err("selected resource control is not a valid tabstop".into());
    }
    let initial_tab_id = w.control_id;
    let next = original::tab_or_group(&mut h.user, h.dialog, tab, false, false)
        .map_err(|e| format!("{e:?}"))?;
    if next == NULL || h.user.window(next).is_none() {
        return Err("invalid second native tab control".into());
    }
    if mnemonics == 0 {
        return Err("expected resource mnemonics".into());
    }
    println!("ORIGINAL_USER_RESOURCE_DIALOG_PASS controls={} mnemonic_matches={} initial_tab_id={} next_tab_id={}",h.controls.len(),mnemonics,initial_tab_id,h.user.window(next).unwrap().control_id);
    Ok(())
}
