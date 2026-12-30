//! Measure native classic menu popups before advertising minimum window sizes.
//! These accessory menus are flat: every command belongs to a top-level bar.
use win31_linux::model::State;

pub fn minimum_with_menus(menu: &State, base: (u16, u16)) -> (u16, u16) {
    let mut width = base.0;
    let mut height = base.1;
    for bar in menu.bars() {
        let mut opened = State::new(menu.menu.clone());
        opened.click(bar.area.x + 1, bar.area.y + 1);
        for row in opened.panels().iter().flatten() {
            width = width
                .max((i32::from(row.area.x) + i32::from(row.area.w) + 1).clamp(1, 32767) as u16);
            height = height
                .max((i32::from(row.area.y) + i32::from(row.area.h) + 1).clamp(1, 32767) as u16);
        }
    }
    (width, height)
}
