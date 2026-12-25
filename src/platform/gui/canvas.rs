//! Drawing and fonts.

use std::rc::Rc;

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{ImageList_Draw, ILD_TRANSPARENT};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS};

use super::{Color, ImageList, Point, Rect, Window};
use crate::platform::wide;

/// Freed once nothing uses it any more.
#[derive(Clone)]
pub struct Font(Rc<FontHandle>);

struct FontHandle(HFONT);

impl Drop for FontHandle {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

impl Font {
    /// The system's interface font at a window's resolution.
    pub fn for_window(window: Window) -> Self {
        unsafe {
            let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
            metrics.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
            let dpi = GetDpiForWindow(window.0);
            let pointer = (&raw mut metrics).cast();
            SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, metrics.cbSize, pointer, 0, dpi);
            Self(Rc::new(FontHandle(CreateFontIndirectW(&metrics.lfMessageFont))))
        }
    }

    /// `height` is in pixels.
    pub fn bold(name: &str, height: i32) -> Self {
        unsafe {
            let mut font: LOGFONTW = std::mem::zeroed();
            // Negative for the height of characters rather than lines.
            font.lfHeight = -height;
            font.lfWeight = FW_BOLD as i32;
            font.lfCharSet = DEFAULT_CHARSET;
            font.lfQuality = ANTIALIASED_QUALITY;
            crate::platform::copy_wide(&mut font.lfFaceName, name);
            Self(Rc::new(FontHandle(CreateFontIndirectW(&font))))
        }
    }

    pub(super) fn raw(&self) -> HFONT {
        self.0 .0
    }

    /// Height of a text on several lines `width` pixels wide.
    pub fn measure_height(&self, text: &str, width: i32) -> i32 {
        let mut area = Rect { right: width, ..Rect::default() }.raw();
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let previous = SelectObject(dc, self.raw());
            DrawTextW(dc, wide(text).as_ptr(), -1, &mut area, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, previous);
            DeleteDC(dc);
        }
        area.bottom
    }
}

/// Place of a line of text in its rectangle.
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    /// Ends with "..." if it is too long.
    LeftShortened,
    /// In the middle vertically.
    LeftMiddle,
    Right,
    /// In the middle both ways. Can overflow.
    Center,
}

impl Align {
    fn format(self) -> DRAW_TEXT_FORMAT {
        DT_SINGLELINE
            | DT_NOPREFIX
            | match self {
                Self::Left => DT_LEFT,
                Self::LeftShortened => DT_LEFT | DT_END_ELLIPSIS,
                Self::LeftMiddle => DT_LEFT | DT_VCENTER,
                Self::Right => DT_RIGHT,
                Self::Center => DT_CENTER | DT_VCENTER | DT_NOCLIP,
            }
    }
}

/// Something to draw on.
pub struct Canvas(HDC);

pub(super) struct Bitmap(pub(super) HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

/// Answers WM_PAINT by drawing off-screen first, to avoid flickering.
pub(super) fn paint(window: Window, draw: impl FnOnce(&Canvas)) {
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(window.0, &mut paint);
        let (width, height) = (window.bounds().right, window.bounds().bottom);
        let bitmap = Bitmap(CreateCompatibleBitmap(screen, width, height));
        draw_on(&bitmap, |canvas| {
            draw(canvas);
            BitBlt(screen, 0, 0, width, height, canvas.0, 0, 0, SRCCOPY);
        });
        EndPaint(window.0, &paint);
    }
}

/// Draws a picture with the colors of the screen.
pub(super) fn draw_bitmap(width: i32, height: i32, draw: impl FnOnce(&Canvas)) -> Bitmap {
    let bitmap = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        ReleaseDC(std::ptr::null_mut(), screen);
        Bitmap(bitmap)
    };
    draw_on(&bitmap, draw);
    bitmap
}

fn draw_on(bitmap: &Bitmap, draw: impl FnOnce(&Canvas)) {
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let previous = SelectObject(dc, bitmap.0);
        let font = GetCurrentObject(dc, OBJ_FONT as u32);
        SetBkMode(dc, TRANSPARENT as i32);
        draw(&Canvas(dc));
        SelectObject(dc, font);
        SelectObject(dc, previous);
        DeleteDC(dc);
    }
}

impl Canvas {
    /// For the texts drawn from now on.
    pub fn set_font(&self, font: &Font) {
        unsafe { SelectObject(self.0, font.raw()) };
    }

    pub fn fill(&self, area: Rect, color: Color) {
        unsafe {
            SetDCBrushColor(self.0, color.raw());
            FillRect(self.0, &area.raw(), GetStockObject(DC_BRUSH));
        }
    }

    /// Covers an area with a translucent color. `opacity` goes from 0 to 255.
    pub fn fade(&self, area: Rect, color: Color, opacity: u8) {
        if area.width() <= 0 || area.height() <= 0 {
            return;
        }
        let bitmap = draw_bitmap(1, 1, |canvas| canvas.fill(Rect { left: 0, top: 0, right: 1, bottom: 1 }, color));
        let blend =
            BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: opacity, AlphaFormat: 0 };
        let (width, height) = (area.width(), area.height());
        draw_on(&bitmap, |source| unsafe {
            AlphaBlend(self.0, area.left, area.top, width, height, source.0, 0, 0, 1, 1, blend);
        });
    }

    /// Draws one line of text and returns its width.
    pub fn text(&self, text: &str, area: Rect, color: Color, align: Align) -> i32 {
        let (text, mut area) = (wide(text), area.raw());
        unsafe {
            SetTextColor(self.0, color.raw());
            DrawTextW(self.0, text.as_ptr(), -1, &mut area, align.format());
            DrawTextW(self.0, text.as_ptr(), -1, &mut area, align.format() | DT_CALCRECT);
        }
        area.right - area.left
    }

    /// Width of one line of text.
    pub fn measure(&self, text: &str) -> i32 {
        let mut area = Rect::default().raw();
        unsafe { DrawTextW(self.0, wide(text).as_ptr(), -1, &mut area, Align::Left.format() | DT_CALCRECT) };
        area.right - area.left
    }

    /// Joins points with a line.
    pub fn line(&self, points: &[Point], width: i32, color: Color) {
        let points = raw_points(points);
        unsafe {
            let pen = CreatePen(PS_SOLID, width, color.raw());
            let previous = SelectObject(self.0, pen);
            Polyline(self.0, points.as_ptr(), points.len() as i32);
            SelectObject(self.0, previous);
            DeleteObject(pen);
        }
    }

    pub fn polygon(&self, corners: &[Point], color: Color) {
        let corners = raw_points(corners);
        self.with_brush(color, Outline::None, || unsafe {
            Polygon(self.0, corners.as_ptr(), corners.len() as i32);
        });
    }

    /// Draws a disc with a thin outline.
    pub fn dot(&self, center: Point, radius: i32, color: Color, outline: Color) {
        let Point { x, y } = center;
        self.with_brush(color, Outline::Color(outline), || unsafe {
            Ellipse(self.0, x - radius, y - radius, x + radius + 1, y + radius + 1);
        });
    }

    pub fn image(&self, images: &ImageList, index: i32, at: Point) {
        unsafe { ImageList_Draw(images.raw(), index, self.0, at.x, at.y, ILD_TRANSPARENT) };
    }

    fn with_brush(&self, color: Color, outline: Outline, draw: impl FnOnce()) {
        unsafe {
            SetDCBrushColor(self.0, color.raw());
            let pen = match outline {
                Outline::None => NULL_PEN,
                Outline::Color(color) => {
                    SetDCPenColor(self.0, color.raw());
                    DC_PEN
                }
            };
            let previous = [DC_BRUSH, pen].map(|object| SelectObject(self.0, GetStockObject(object)));
            draw();
            previous.into_iter().for_each(|object| {
                SelectObject(self.0, object);
            });
        }
    }
}

enum Outline {
    None,
    Color(Color),
}

fn raw_points(points: &[Point]) -> Vec<POINT> {
    points.iter().map(|point| POINT { x: point.x, y: point.y }).collect()
}

/// Draws off-screen and returns the pixels, from the top row down.
#[cfg(test)]
pub fn render(width: i32, height: i32, draw: impl FnOnce(&Canvas)) -> Vec<u32> {
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let (null, file) = (std::ptr::null_mut(), std::ptr::null_mut());
        let bitmap = Bitmap(CreateDIBSection(null, &info, DIB_RGB_COLORS, &mut bits, file, 0));
        draw_on(&bitmap, draw);
        GdiFlush();
        std::slice::from_raw_parts(bits as *const u32, (width * height) as usize).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_shapes_in_the_right_color() {
        let (white, red) = (Color::new(0xFFFFFF), Color::new(0xC01020));
        let all = Rect { left: 0, top: 0, right: 20, bottom: 20 };
        let pixels = render(20, 20, |canvas| {
            canvas.fill(all, white);
            canvas.dot(Point { x: 5, y: 5 }, 3, red, white);
            canvas.fade(Rect { left: 10, ..all }, Color::new(0), 128);
        });
        let at = |x: usize, y: usize| pixels[y * 20 + x] & 0xFFFFFF;
        assert_eq!((at(5, 5), at(0, 0), at(5, 15)), (0xC01020, 0xFFFFFF, 0xFFFFFF));
        assert!((0x7A..0x85).contains(&(at(15, 15) & 0xFF)), "{:x}", at(15, 15));
    }
}
