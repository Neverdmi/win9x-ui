#[path = "../win16_frame_original.rs"]
mod original;
use win31_linux::win16_frame::{CaptionStyle, FrameRect, FrameTheme, PushButton};

fn main() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() != 3 {
        return Err(
            "usage: win16-frame-proof CONFIG.ASM DISPLAY.RC PRIVATE_OUTPUT_DIRECTORY".into(),
        );
    }
    let theme = FrameTheme::load(&a[0], &a[1])?;
    let out = std::path::Path::new(&a[2]);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let buttons = [
        PushButton {
            rect: FrameRect::new(30, 50, 120, 80),
            default: false,
            pressed: false,
        },
        PushButton {
            rect: FrameRect::new(140, 50, 230, 80),
            default: false,
            pressed: true,
        },
        PushButton {
            rect: FrameRect::new(30, 95, 120, 125),
            default: true,
            pressed: false,
        },
    ];
    let title = "Native USER frame";
    let active = original::render(
        &theme,
        300,
        170,
        title,
        (8, 13),
        CaptionStyle::default(),
        true,
        &buttons,
    )?;
    let inactive = original::render(
        &theme,
        300,
        170,
        title,
        (8, 13),
        CaptionStyle::default(),
        false,
        &buttons,
    )?;
    if active.bitmap_blits != 3
        || inactive.bitmap_blits != 3
        || active.text.len() != 1
        || active.text[0].text != title
        || active.frame_fallbacks < 4
        || active.pattern_blits < 20
        || active.pixels == inactive.pixels
    {
        return Err(format!(
            "unexpected original native frame result {}/{}/{}",
            active.bitmap_blits, active.frame_fallbacks, active.pattern_blits
        ));
    }
    if active.client_rect != FrameRect::new(4, 21, 296, 166)
        || active.caption_rect != Some(FrameRect::new(23, 4, 258, 20))
    {
        return Err(format!(
            "original active client/caption bounds: {:?} {:?}",
            active.client_rect, active.caption_rect
        ));
    }
    use win31_linux::win16_frame::{CaptionGlyph, GlyphRun};
    let expected = [
        GlyphRun {
            kind: CaptionGlyph::SystemMenu,
            rect: FrameRect::new(4, 4, 22, 20),
        },
        GlyphRun {
            kind: CaptionGlyph::Minimize,
            rect: FrameRect::new(258, 4, 277, 20),
        },
        GlyphRun {
            kind: CaptionGlyph::Maximize,
            rect: FrameRect::new(277, 4, 296, 20),
        },
    ];
    if active.glyphs != expected {
        return Err(format!("original glyph destinations: {:?}", active.glyphs));
    }
    println!(
        "ORIGINAL_CLIENT_AND_CAPTION_HIT_GEOMETRY_PASS {:?} {:?} {:?}",
        active.client_rect, active.caption_rect, active.glyphs
    );
    let sample = active.pixel(30, 50);
    if sample != active.pixel(140, 50) || sample == active.pixel(75, 50) {
        return Err("original pushbutton corner/frame geometry not visible".into());
    }
    let normal: Vec<_> = (0..30)
        .flat_map(|y| (0..90).map(move |x| (x, y)))
        .map(|(x, y)| active.pixel(30 + x, 50 + y))
        .collect();
    let pressed: Vec<_> = (0..30)
        .flat_map(|y| (0..90).map(move |x| (x, y)))
        .map(|(x, y)| active.pixel(140 + x, 50 + y))
        .collect();
    let default: Vec<_> = (0..30)
        .flat_map(|y| (0..90).map(move |x| (x, y)))
        .map(|(x, y)| active.pixel(30 + x, 95 + y))
        .collect();
    if normal == pressed || normal == default {
        return Err("original button styles did not change raster".into());
    }
    let modal = original::render(
        &theme,
        300,
        170,
        title,
        (8, 13),
        CaptionStyle {
            modal_dialog: true,
            sizing_border: false,
            minimize_button: false,
            maximize_button: false,
            ..Default::default()
        },
        true,
        &buttons,
    )?;
    if modal.bitmap_blits != 1 || modal.text.len() != 1 || modal.pixels == active.pixels {
        return Err("original dialog caption path not verified".into());
    }
    let restored = original::render(
        &theme,
        300,
        170,
        title,
        (8, 13),
        CaptionStyle {
            maximized: true,
            ..Default::default()
        },
        true,
        &buttons,
    )?;
    if restored.bitmap_blits != 3 || restored.pixels == active.pixels {
        return Err("original restore bitmap path not verified".into());
    }
    let hidden = original::render(
        &theme,
        300,
        170,
        title,
        (8, 13),
        CaptionStyle {
            minimized: true,
            ..Default::default()
        },
        true,
        &[],
    )?;
    if hidden.bitmap_blits != 0 || hidden.pattern_blits != 0 || !hidden.text.is_empty() {
        return Err("original minimized path not skipped".into());
    }
    for (name, image) in [
        ("active", &active),
        ("inactive", &inactive),
        ("modal", &modal),
        ("restore", &restored),
    ] {
        image
            .write_ppm(out.join(format!("{name}.ppm")))
            .map_err(|e| e.to_string())?;
        println!(
            "{name}: pat={} bitmap={} frame_fallbacks={} caption={:?}",
            image.pattern_blits, image.bitmap_blits, image.frame_fallbacks, image.text
        );
    }
    println!("ORIGINAL_USER_FRAME_BUTTON_CAPTION_PASS real palette and OEM glyphs, 5 frame states, 3 button states");
    Ok(())
}
