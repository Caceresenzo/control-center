//! Positions, sizes and colors.

use windows_sys::Win32::Foundation::{COLORREF, POINT, RECT};

/// In pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// In pixels. The right and bottom edges are excluded.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn inset(self, margin: i32) -> Self {
        Self {
            left: self.left + margin,
            top: self.top + margin,
            right: self.right - margin,
            bottom: self.bottom - margin,
        }
    }

    pub(super) fn raw(self) -> RECT {
        RECT { left: self.left, top: self.top, right: self.right, bottom: self.bottom }
    }
}

impl From<RECT> for Rect {
    fn from(RECT { left, top, right, bottom }: RECT) -> Self {
        Self { left, top, right, bottom }
    }
}

impl From<POINT> for Point {
    fn from(POINT { x, y }: POINT) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    /// From `0xRRGGBB`.
    pub const fn new(rgb: u32) -> Self {
        Self { red: (rgb >> 16) as u8, green: (rgb >> 8) as u8, blue: rgb as u8 }
    }

    /// Mixes two colors. `amount` goes from 0 (this one) to 1 (`other`).
    pub fn blend(self, other: Self, amount: f32) -> Self {
        let mix = |from: u8, to: u8| {
            let (from, to) = (f32::from(from), f32::from(to));
            (from + (to - from) * amount.clamp(0.0, 1.0)).round() as u8
        };
        Self { red: mix(self.red, other.red), green: mix(self.green, other.green), blue: mix(self.blue, other.blue) }
    }

    pub(super) fn raw(self) -> COLORREF {
        u32::from_le_bytes([self.red, self.green, self.blue, 0])
    }
}

/// A rectangle to place controls in. Lengths given to its methods are in 1/96 inch.
#[derive(Clone, Copy)]
pub struct Area {
    pub(super) rect: Rect,
    pub(super) dpi: i32,
}

impl Area {
    fn px(&self, length: i32) -> i32 {
        length * self.dpi / 96
    }

    pub fn inset(self, margin: i32) -> Self {
        Self { rect: self.rect.inset(self.px(margin)), ..self }
    }

    pub fn split_top(self, height: i32, gap: i32) -> (Self, Self) {
        let (mut top, mut rest) = (self, self);
        top.rect.bottom = self.rect.top + self.px(height);
        rest.rect.top = top.rect.bottom + self.px(gap);
        (top, rest)
    }

    /// Returns the rest first, then the bottom part.
    pub fn split_bottom(self, height: i32, gap: i32) -> (Self, Self) {
        let (mut rest, mut bottom) = (self, self);
        bottom.rect.top = self.rect.bottom - self.px(height);
        rest.rect.bottom = bottom.rect.top - self.px(gap);
        (rest, bottom)
    }

    pub fn split_left(self, width: i32, gap: i32) -> (Self, Self) {
        let (mut left, mut rest) = (self, self);
        left.rect.right = self.rect.left + self.px(width);
        rest.rect.left = left.rect.right + self.px(gap);
        (left, rest)
    }

    /// Returns the rest first, then the right part.
    pub fn split_right(self, width: i32, gap: i32) -> (Self, Self) {
        let (mut rest, mut right) = (self, self);
        right.rect.left = self.rect.right - self.px(width);
        rest.rect.right = right.rect.left - self.px(gap);
        (rest, right)
    }

    /// Splits into columns of the same width.
    pub fn columns<const N: usize>(self, gap: i32) -> [Self; N] {
        let (count, gap) = (N as i32, self.px(gap));
        let width = (self.rect.width() - gap * (count - 1)) / count;
        std::array::from_fn(|index| {
            let left = self.rect.left + index as i32 * (width + gap);
            Self { rect: Rect { left, right: left + width, ..self.rect }, ..self }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blends_colors() {
        let (black, white) = (Color::new(0), Color::new(0xFFFFFF));
        assert_eq!([0.0, 0.2, 1.0, 9.0].map(|x| black.blend(white, x)), [black, Color::new(0x333333), white, white]);
        // Windows wants the bytes the other way around.
        assert_eq!(Color::new(0x112233).raw(), 0x332211);
    }

    #[test]
    fn splits_areas_at_the_resolution_of_the_window() {
        let area = Area { rect: Rect { left: 0, top: 0, right: 300, bottom: 150 }, dpi: 144 };
        let (rest, right) = area.split_right(100, 10);
        assert_eq!((rest.rect.right, right.rect.left, right.rect.right), (135, 150, 300));
        let (top, rest) = area.split_top(20, 10);
        assert_eq!((top.rect.bottom, rest.rect.top), (30, 45));
        assert_eq!(area.columns(20).map(|column: Area| (column.rect.left, column.rect.right)), [(0, 135), (165, 300)]);
    }
}
