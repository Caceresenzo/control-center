//! Icons, and lists of small pictures of the same size.

use std::rc::Rc;

use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::canvas::draw_bitmap;
use super::{Canvas, Color};
use crate::platform::wide;

/// Copies share the same pictures.
#[derive(Clone)]
pub struct ImageList(Rc<ListHandle>);

struct ListHandle(HIMAGELIST);

impl Drop for ListHandle {
    fn drop(&mut self) {
        unsafe { ImageList_Destroy(self.0) };
    }
}

impl ImageList {
    /// For icons of `size` pixels. The first one is the default icon of programs.
    pub fn of_icons(size: i32) -> Self {
        unsafe {
            let list = ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, 32, 32);
            ImageList_ReplaceIcon(list, -1, LoadIconW(std::ptr::null_mut(), IDI_APPLICATION));
            Self(Rc::new(ListHandle(list)))
        }
    }

    /// Draws `count` pictures of `size` pixels. `transparent` pixels are left out.
    pub fn of_drawings(size: i32, count: usize, transparent: Color, draw: impl Fn(&Canvas, usize)) -> Self {
        let list = unsafe { ImageList_Create(size, size, ILC_COLOR24 | ILC_MASK, count as i32, 0) };
        for index in 0..count {
            let bitmap = draw_bitmap(size, size, |canvas| draw(canvas, index));
            unsafe { ImageList_AddMasked(list, bitmap.0, transparent.raw()) };
        }
        Self(Rc::new(ListHandle(list)))
    }

    /// Returns the index of the icon.
    pub fn add(&self, icon: &Icon) -> Option<i32> {
        let index = unsafe { ImageList_ReplaceIcon(self.raw(), -1, icon.0) };
        (index >= 0).then_some(index)
    }

    pub(super) fn raw(&self) -> HIMAGELIST {
        self.0 .0
    }
}

pub struct Icon(pub(super) HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.0) };
    }
}

impl Icon {
    /// Size of tray icons, in pixels.
    pub fn small_size() -> i32 {
        unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }
    }

    /// An opaque square of `size` pixels.
    pub fn draw(size: i32, draw: impl FnOnce(&Canvas)) -> Self {
        let color = draw_bitmap(size, size, draw);
        // All zeros: fully opaque. Rows are padded to 16 bits.
        let mask = vec![0u8; ((size as usize).div_ceil(16) * 2) * size as usize];
        unsafe {
            let mask = CreateBitmap(size, size, 1, 1, mask.as_ptr().cast());
            let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color.0 };
            let icon = CreateIconIndirect(&info);
            DeleteObject(mask);
            Self(icon)
        }
    }

    /// Icon of the program at `path`.
    pub fn of_program(path: &str, size: i32) -> Option<Self> {
        // PrivateExtractIconsW takes a fixed-size buffer.
        let mut file = [0u16; 260];
        let path = wide(path);
        file.get_mut(..path.len())?.copy_from_slice(&path);
        let (mut icon, mut id): (HICON, u32) = (std::ptr::null_mut(), 0);
        unsafe { PrivateExtractIconsW(file.as_ptr(), 0, size, size, &mut icon, &mut id, 1, 0) };
        (!icon.is_null()).then_some(Self(icon))
    }

    /// Average color of the opaque pixels of an icon of `size` pixels.
    pub fn average_color(&self, size: i32) -> Option<Color> {
        let pixels = unsafe { self.pixels(size)? };
        let opaque = || pixels.iter().filter(|[.., alpha]| *alpha > 128);
        let count = opaque().count() as u32;
        let average = |channel: usize| opaque().map(|pixel| u32::from(pixel[channel])).sum::<u32>().checked_div(count);
        Some(Color { red: average(2)? as u8, green: average(1)? as u8, blue: average(0)? as u8 })
    }

    /// Blue, green, red and alpha of each pixel.
    unsafe fn pixels(&self, size: i32) -> Option<Vec<[u8; 4]>> {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(self.0, &mut info) == 0 {
            return None;
        }
        let mut header: BITMAPINFO = std::mem::zeroed();
        header.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        header.bmiHeader.biWidth = size;
        header.bmiHeader.biHeight = size;
        header.bmiHeader.biPlanes = 1;
        header.bmiHeader.biBitCount = 32;
        let mut pixels = vec![[0u8; 4]; (size * size) as usize];
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        GetDIBits(dc, info.hbmColor, 0, size as u32, pixels.as_mut_ptr().cast(), &mut header, DIB_RGB_COLORS);
        DeleteDC(dc);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::gui::Rect;

    #[test]
    fn averages_the_color_of_an_icon() {
        // An alpha channel is needed to count pixels: only program icons have one.
        let icon = Icon::of_program(r"C:\Windows\explorer.exe", 16).unwrap();
        let Color { red, green, blue } = icon.average_color(16).unwrap();
        assert!(red > blue && green > blue, "Explorer is a yellow folder, not {red} {green} {blue}");
        assert!(Icon::of_program(r"C:\missing.exe", 16).is_none());
    }

    #[test]
    fn collects_icons() {
        let icons = ImageList::of_icons(16);
        let square = Rect { left: 0, top: 0, right: 16, bottom: 16 };
        let icon = Icon::draw(16, |canvas| canvas.fill(square, Color::new(0xFF0000)));
        assert_eq!([icons.add(&icon), icons.add(&icon)], [Some(1), Some(2)]);
    }
}
