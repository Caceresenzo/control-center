//! Colors of the app, light or dark like the other programs.

use crate::platform::gui::{self, Color, Colors};

pub struct Palette {
    /// Background of windows, controls and charts.
    pub surface: Color,
    pub text: Color,
    pub secondary_text: Color,
    /// Background of the selected row.
    pub selection: Color,
    pub grid: Color,
    /// Timeline without data.
    pub empty: Color,
    /// Chart lines, told apart by people with any color vision.
    pub lines: [Color; 2],
    /// Background of the largest value of a column. Text stays readable on it.
    pub heat: Color,
}

static LIGHT: Palette = Palette {
    surface: Color::new(0xFFFFFF),
    text: Color::new(0x191919),
    secondary_text: Color::new(0x666666),
    selection: Color::new(0xD6D6D6),
    grid: Color::new(0xE4E4E4),
    empty: Color::new(0xF3F3F3),
    lines: [Color::new(0x257DE0), Color::new(0xF47230)],
    heat: Color::new(0x84B9F3),
};

static DARK: Palette = Palette {
    surface: Color::new(0x191919),
    text: Color::new(0xEFEFEF),
    secondary_text: Color::new(0x9C9C9C),
    selection: Color::new(0x454545),
    grid: Color::new(0x383838),
    empty: Color::new(0x242424),
    lines: [Color::new(0x338CED), Color::new(0xE76624)],
    heat: Color::new(0x1B64BE),
};

impl Palette {
    /// Those that native controls need.
    fn native(&self) -> Colors {
        Colors { surface: self.surface, text: self.text, secondary_text: self.secondary_text }
    }
}

/// To call before creating any window.
pub fn start() {
    gui::start(LIGHT.native(), DARK.native());
}

/// The one of the current theme.
pub fn palette() -> &'static Palette {
    if gui::is_dark() {
        &DARK
    } else {
        &LIGHT
    }
}
