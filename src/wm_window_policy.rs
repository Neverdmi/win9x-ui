//! Local window layout policies shared by resize operations and the minimized shelf.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub min: u16,
    pub max: u16,
    base: u16,
    step: u16,
}
impl Axis {
    const fn new(min: u16) -> Self {
        Self {
            min,
            max: 4000,
            base: 0,
            step: 1,
        }
    }
    fn from_hints(
        floor: u16,
        min: Option<u32>,
        max: Option<u32>,
        base: Option<u32>,
        step: Option<u32>,
    ) -> Self {
        let valid = |v: Option<u32>| v.filter(|&v| v > 0 && v <= 4000).map(|v| v as u16);
        let supplied_min = valid(min);
        let min = supplied_min.unwrap_or(floor).max(floor);
        // Ignore a malformed conflicting upper bound instead of producing an
        // unusable frame. The renderer itself has hard safe bounds.
        let max = valid(max).unwrap_or(4000).max(min);
        let base = base
            .filter(|&v| v <= 4000)
            .map(|v| v as u16)
            .unwrap_or(supplied_min.unwrap_or(0));
        let step = valid(step).unwrap_or(1);
        Self {
            min,
            max,
            base,
            step,
        }
    }
    pub fn fixed(self) -> bool {
        self.min == self.max
    }
    pub fn constrain(self, requested: i32) -> u16 {
        let lo = i32::from(self.min);
        let hi = i32::from(self.max);
        let req = requested.clamp(lo, hi);
        if self.fixed() || self.step == 1 {
            return req as u16;
        }
        let base = i32::from(self.base);
        let step = i32::from(self.step);
        let lower = lo.max(base);
        let first = lower + (base - lower).rem_euclid(step);
        if first > hi {
            return req as u16;
        } // incoherent increment: honor bounds
        let req = req.max(first);
        (req - (req - base).rem_euclid(step)).clamp(lo, hi) as u16
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SizeHints {
    pub width: Axis,
    pub height: Axis,
}
impl Default for SizeHints {
    fn default() -> Self {
        Self {
            width: Axis::new(80),
            height: Axis::new(32),
        }
    }
}
impl SizeHints {
    /// ICCCM XSizeHints, 32-bit wire layout. Old short structures and invalid
    /// values are tolerated; only fields present under the relevant flag apply.
    pub fn parse(v: &[u32]) -> Self {
        let Some(&flags) = v.first() else {
            return Self::default();
        };
        let at = |flag: u32, index: usize| {
            if flags & flag != 0 {
                v.get(index).copied()
            } else {
                None
            }
        };
        Self {
            width: Axis::from_hints(
                80,
                at(1 << 4, 5),
                at(1 << 5, 7),
                at(1 << 8, 15),
                at(1 << 6, 9),
            ),
            height: Axis::from_hints(
                32,
                at(1 << 4, 6),
                at(1 << 5, 8),
                at(1 << 8, 16),
                at(1 << 6, 10),
            ),
        }
    }
    pub fn fixed(self) -> bool {
        self.width.fixed() && self.height.fixed()
    }
    pub fn constrain(self, w: i32, h: i32) -> (u16, u16) {
        (self.width.constrain(w), self.height.constrain(h))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub x: u16,
    pub w: u16,
}
impl Span {
    pub fn contains(self, x: u16) -> bool {
        x >= self.x && x - self.x < self.w
    }
}
pub const TILE_W: u16 = 144;
pub const PAD: u16 = 4;
pub const GAP: u16 = 4;
#[derive(Debug)]
pub struct ShelfLayout {
    pub visible: Vec<(usize, Span)>,
    pub prev: Option<Span>,
    pub next: Option<Span>,
    pub page: usize,
    pub last_page: usize,
}
impl ShelfLayout {
    pub fn new(width: u16, n: usize, requested_page: usize) -> Self {
        let usable = width.saturating_sub(2 * PAD).max(1);
        let natural = usize::from((usable + GAP) / (TILE_W + GAP)).max(1);
        let overflow = n > natural && n > 1;
        let arrow = 20.min(usable.saturating_sub(12) / 4).max(1);
        let inset = if overflow { arrow + GAP } else { 0 };
        let area = usable.saturating_sub(2 * inset).max(1);
        let cap = usize::from((area + GAP) / (TILE_W + GAP)).max(1);
        let last_page = n.saturating_sub(1) / cap;
        let page = requested_page.min(last_page);
        let tile = TILE_W.min(area);
        let start = page * cap;
        let visible = (start..start.saturating_add(cap).min(n))
            .enumerate()
            .map(|(i, id)| {
                (
                    id,
                    Span {
                        x: PAD + inset + (i as u16) * (tile + GAP),
                        w: tile,
                    },
                )
            })
            .collect();
        Self {
            visible,
            prev: overflow.then_some(Span { x: PAD, w: arrow }),
            next: overflow.then_some(Span {
                x: width.saturating_sub(PAD + arrow),
                w: arrow,
            }),
            page,
            last_page,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constraints_and_increments() {
        let mut v = [0u32; 18];
        v[0] = (1 << 4) | (1 << 5) | (1 << 6) | (1 << 8);
        v[5] = 243;
        v[6] = 100;
        v[7] = 499;
        v[8] = 100;
        v[9] = 10;
        v[10] = 3;
        v[15] = 3;
        v[16] = 0;
        let s = SizeHints::parse(&v);
        assert_eq!(s.constrain(0, 900), (243, 100));
        assert_eq!(s.constrain(317, 50), (313, 100));
        assert_eq!(s.constrain(900, 100), (493, 100));
        assert!(s.height.fixed() && !s.fixed());
        assert_eq!(SizeHints::parse(&[]).constrain(0, 0), (80, 32));
        v[7] = 10;
        assert_eq!(SizeHints::parse(&v).width.constrain(200), (243));
    }
    #[test]
    fn shelf_overflow_stays_inside_bounds() {
        for width in [80, 160, 640, 1024] {
            let l = ShelfLayout::new(width, 50, usize::MAX);
            assert_eq!(l.page, l.last_page);
            assert_eq!(l.visible.last().unwrap().0, 49);
            assert!(l.visible.iter().all(|(_, r)| r.x + r.w <= width));
            assert!(l.prev.is_some() && l.next.is_some());
        }
        assert_eq!(ShelfLayout::new(640, 0, 0).visible.len(), 0);
        assert_eq!(ShelfLayout::new(640, 2, 5).page, 0);
    }
}
