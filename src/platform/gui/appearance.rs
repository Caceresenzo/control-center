//! Light and dark native controls, following the Windows setting for apps.
//!
//! Windows has no documented dark mode for native controls: this uses the functions behind
//! Explorer's, and stays light if they are missing.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Color, Window};
use crate::platform::registry::{self, Root};
use crate::platform::{from_wide, wide};

const SETTING_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const SETTING: &str = "AppsUseLightTheme";
/// Text of the WM_SETTINGCHANGE sent when it changes.
const SETTING_CHANGED: &str = "ImmersiveColorSet";
/// Forces "dark" or "light" in debug builds.
const OVERRIDE: &str = "CONTROL_CENTER_THEME";

/// Colors of windows and controls.
#[derive(Clone, Copy)]
pub struct Colors {
    /// Background.
    pub surface: Color,
    pub text: Color,
    pub secondary_text: Color,
}

/// Values of the undocumented `PreferredAppMode`.
#[repr(i32)]
#[derive(Clone, Copy)]
enum AppMode {
    FollowSystem = 1,
    Dark = 2,
    Light = 3,
}

/// Undocumented functions of uxtheme.dll, only available by number.
struct Functions {
    refresh_policy: unsafe extern "system" fn(),
    allow_dark_window: unsafe extern "system" fn(HWND, bool) -> bool,
    set_app_mode: unsafe extern "system" fn(AppMode) -> i32,
    flush_menus: unsafe extern "system" fn(),
}

static FUNCTIONS: OnceLock<Option<Functions>> = OnceLock::new();
static IS_DARK: AtomicBool = AtomicBool::new(false);
/// Light, then dark.
static COLORS: OnceLock<[Colors; 2]> = OnceLock::new();

#[allow(clippy::missing_transmute_annotations)] // The source type is always FARPROC's.
fn functions() -> Option<&'static Functions> {
    let load = || unsafe {
        let library = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let function = |number: usize| GetProcAddress(library, number as *const u8);
        Some(Functions {
            refresh_policy: std::mem::transmute(function(104)?),
            allow_dark_window: std::mem::transmute(function(133)?),
            set_app_mode: std::mem::transmute(function(135)?),
            flush_menus: std::mem::transmute(function(136)?),
        })
    };
    FUNCTIONS.get_or_init(load).as_ref()
}

fn forced() -> Option<AppMode> {
    let value = std::env::var(OVERRIDE).ok().filter(|_| cfg!(debug_assertions))?;
    Some(if value == "dark" { AppMode::Dark } else { AppMode::Light })
}

/// Chooses the colors of every window. To call before creating any.
pub fn start(light: Colors, dark: Colors) {
    COLORS.get_or_init(|| [light, dark]);
    if let Some(functions) = functions() {
        unsafe { (functions.set_app_mode)(forced().unwrap_or(AppMode::FollowSystem)) };
    }
    refresh();
}

/// Reads the Windows setting again.
pub(super) fn refresh() {
    let Some(functions) = functions() else { return };
    let is_dark = match forced() {
        Some(mode) => matches!(mode, AppMode::Dark),
        None => registry::read_u32(Root::CurrentUser, SETTING_KEY, SETTING) == Some(0),
    };
    IS_DARK.store(is_dark, Relaxed);
    unsafe {
        (functions.refresh_policy)();
        (functions.flush_menus)();
    }
}

/// Whether this message says that the setting changed.
pub(super) unsafe fn is_change(message: u32, lparam: LPARAM) -> bool {
    message == WM_SETTINGCHANGE && lparam != 0 && from_wide(lparam as *const u16) == SETTING_CHANGED
}

pub fn is_dark() -> bool {
    IS_DARK.load(Relaxed)
}

pub(super) fn colors() -> Colors {
    let default = || {
        let plain = Colors { surface: Color::new(0xFFFFFF), text: Color::new(0), secondary_text: Color::new(0x666666) };
        [plain, plain]
    };
    COLORS.get_or_init(default)[usize::from(is_dark())]
}

impl Window {
    /// Applies the current theme to a top-level window.
    pub fn apply_theme(self) {
        let is_dark = is_dark();
        let value = i32::from(is_dark);
        unsafe {
            allow_dark(self, is_dark);
            let attribute = DWMWA_USE_IMMERSIVE_DARK_MODE as u32;
            DwmSetWindowAttribute(self.0, attribute, (&raw const value).cast(), size_of::<i32>() as u32);
            // An open window only redraws its title bar when its activation changes.
            if IsWindowVisible(self.0) != 0 {
                let is_active = usize::from(GetForegroundWindow() == self.0);
                self.send(WM_NCACTIVATE, 1 - is_active, 0);
                self.send(WM_NCACTIVATE, is_active, 0);
            }
            let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
            RedrawWindow(self.0, std::ptr::null(), std::ptr::null_mut(), flags);
        }
    }
}

/// Which of Explorer's styles a control uses.
#[derive(Clone, Copy)]
pub(super) enum Style {
    Default,
    TextBox,
    Header,
}

pub(super) fn apply_to_control(control: Window, style: Style) {
    let is_dark = is_dark();
    let name = match (style, is_dark) {
        (Style::Default, true) => "DarkMode_Explorer",
        (Style::Default, false) => "Explorer",
        (Style::TextBox, true) => "DarkMode_CFD",
        (Style::TextBox, false) => "CFD",
        (Style::Header, _) => "ItemsView",
    };
    unsafe {
        allow_dark(control, is_dark);
        SetWindowTheme(control.0, wide(name).as_ptr(), std::ptr::null());
        control.send(WM_THEMECHANGED, 0, 0);
    }
}

unsafe fn allow_dark(window: Window, is_dark: bool) {
    if let Some(functions) = functions() {
        (functions.allow_dark_window)(window.0, is_dark);
    }
}

/// Answers WM_ERASEBKGND.
pub(super) unsafe fn erase(window: Window, dc: HDC) -> LRESULT {
    SetDCBrushColor(dc, colors().surface.raw());
    FillRect(dc, &window.bounds().raw(), GetStockObject(DC_BRUSH));
    1
}

/// Answers the messages asking a window for the colors of its controls.
pub(super) unsafe fn control_colors(dc: HDC) -> LRESULT {
    let Colors { surface, text, .. } = colors();
    SetTextColor(dc, text.raw());
    SetBkColor(dc, surface.raw());
    SetDCBrushColor(dc, surface.raw());
    GetStockObject(DC_BRUSH) as LRESULT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_windows_has_the_dark_functions() {
        assert!(functions().is_some());
    }
}
