//! Creating windows and acting on them.

use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetCapture, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::event::{self, Handler};
use super::{Area, Font, Rect, Waker};
use crate::platform::wide;

/// Windows made of controls.
const CONTAINER_CLASS: &str = "ControlCenterWindow";
/// Windows drawn by their handler.
const CANVAS_CLASS: &str = "ControlCenterCanvas";
/// Number of the icon embedded by `build.rs`.
const APP_ICON: usize = 1;
/// Windows have at most one.
const TIMER: usize = 1;

/// Refers to a window, which Windows may have destroyed: everything then does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Window(pub(super) HWND);

/// Border and buttons of a top-level window.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Resizable,
    Fixed,
    Dialog,
    ResizableDialog,
}

impl Frame {
    fn style(self) -> WINDOW_STYLE {
        let dialog = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        WS_CLIPCHILDREN
            | match self {
                Self::Resizable => WS_OVERLAPPEDWINDOW,
                Self::Fixed => WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                Self::Dialog => dialog,
                Self::ResizableDialog => dialog | WS_THICKFRAME,
            }
    }

    fn is_dialog(self) -> bool {
        matches!(self, Self::Dialog | Self::ResizableDialog)
    }
}

/// Creation. Until `attach`, windows ignore what happens to them.
impl Window {
    /// Never shown, but receives what Windows sends to every program. `name` is for `exists`.
    pub fn hidden(name: &str) -> Self {
        register_class(name, 0, event::container_proc);
        // A real top-level window: message-only ones are left out by Windows.
        Self::create(0, name, name, WS_POPUP, 0, None, 0)
    }

    /// Whether any program has a window created by `hidden` with this name.
    pub fn exists(name: &str) -> bool {
        unsafe { !FindWindowW(wide(name).as_ptr(), std::ptr::null()).is_null() }
    }

    /// Hidden until `activate` or `run_modal`. Closes along with `owner`, and stays above it.
    pub fn top_level(title: &str, frame: Frame, owner: Option<Self>) -> Self {
        register_class(CONTAINER_CLASS, 0, event::container_proc);
        // Without a window to stay above, it could open behind the others.
        let extended = if frame.is_dialog() && owner.is_none() { WS_EX_TOPMOST } else { 0 };
        let position = if frame.is_dialog() { 0 } else { CW_USEDEFAULT };
        Self::create(extended, CONTAINER_CLASS, title, frame.style(), position, owner, 0)
    }

    /// Part of a window, made of controls.
    pub fn container(parent: Self, id: u16) -> Self {
        register_class(CONTAINER_CLASS, 0, event::container_proc);
        Self::control(parent, CONTAINER_CLASS, "", WS_CLIPCHILDREN, id)
    }

    /// Part of a window, drawn by its handler in answer to `Event::Paint`.
    pub fn canvas(parent: Self, id: u16) -> Self {
        register_class(CANVAS_CLASS, CS_HREDRAW | CS_VREDRAW, event::canvas_proc);
        Self::control(parent, CANVAS_CLASS, "", 0, id)
    }

    /// Visible child window. The parent places it later.
    pub(super) fn control(parent: Self, class: &str, text: &str, style: WINDOW_STYLE, id: u16) -> Self {
        Self::create(0, class, text, WS_CHILD | WS_VISIBLE | style, 0, Some(parent), id)
    }

    pub(super) fn create(
        extended: WINDOW_EX_STYLE,
        class: &str,
        text: &str,
        style: WINDOW_STYLE,
        position: i32,
        parent: Option<Self>,
        id: u16,
    ) -> Self {
        let (class, text) = (wide(class), wide(text));
        let parent = raw_or_null(parent);
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let (class, text, menu) = (class.as_ptr(), text.as_ptr(), id as usize as HMENU);
            let null = std::ptr::null();
            Self(CreateWindowExW(extended, class, text, style, position, position, 0, 0, parent, menu, instance, null))
        }
    }

    /// Sends what happens to this window to `handler`, kept until the window is destroyed.
    pub fn attach(self, handler: Rc<dyn Handler>) {
        event::attach(self, handler);
    }
}

fn register_class(name: &str, style: WNDCLASS_STYLES, procedure: event::Procedure) {
    let name = wide(name);
    unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = style;
        class.lpfnWndProc = Some(procedure);
        class.hInstance = GetModuleHandleW(std::ptr::null());
        class.hIcon = LoadIconW(class.hInstance, APP_ICON as *const u16);
        class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        class.lpszClassName = name.as_ptr();
        // Fails harmlessly when the class already exists.
        RegisterClassW(&class);
    }
}

pub(super) fn raw_or_null(window: Option<Window>) -> HWND {
    window.map_or(std::ptr::null_mut(), |window| window.0)
}

/// Size and position.
impl Window {
    fn dpi(self) -> i32 {
        unsafe { GetDpiForWindow(self.0) as i32 }
    }

    /// Converts 1/96 inch to pixels.
    pub fn scale(self, length: i32) -> i32 {
        length * self.dpi() / 96
    }

    /// Inside of the window. The left and top are always 0.
    pub fn bounds(self) -> Rect {
        let mut bounds = Rect::default().raw();
        unsafe { GetClientRect(self.0, &mut bounds) };
        bounds.into()
    }

    /// Inside of the window, to place controls.
    pub fn area(self) -> Area {
        Area { rect: self.bounds(), dpi: self.dpi() }
    }

    /// Moves the window there.
    pub fn place(self, area: Area) {
        self.set_position(area.rect, 0);
    }

    pub(super) fn set_position(self, rect: Rect, flags: SET_WINDOW_POS_FLAGS) {
        let (width, height) = (rect.width().max(0), rect.height().max(0));
        let flags = flags | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.0, std::ptr::null_mut(), rect.left, rect.top, width, height, flags) };
    }

    /// Resizes the window, in pixels with its frame, in the middle of its screen. Never larger than the screen.
    pub fn place_centered(self, width: i32, height: i32) {
        let work = unsafe {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(self.0, MONITOR_DEFAULTTONEAREST), &mut info);
            Rect::from(info.rcWork)
        };
        let (width, height) = (width.min(work.width()), height.min(work.height()));
        let left = (work.left + work.right - width) / 2;
        let top = (work.top + work.bottom - height) / 2;
        self.set_position(Rect { left, top, right: left + width, bottom: top + height }, 0);
    }

    /// Resizes the window, in pixels with its frame.
    pub fn resize(self, width: i32, height: i32) {
        self.set_position(Rect { left: 0, top: 0, right: width, bottom: height }, SWP_NOMOVE);
    }

    /// Size with the frame, in pixels, for an inside of this size.
    pub fn with_frame(self, width: i32, height: i32) -> (i32, i32) {
        let mut frame = RECT { left: 0, top: 0, right: width, bottom: height };
        unsafe {
            let style = |index| GetWindowLongPtrW(self.0, index) as u32;
            AdjustWindowRectExForDpi(&mut frame, style(GWL_STYLE), 0, style(GWL_EXSTYLE), self.dpi() as u32);
        }
        (frame.right - frame.left, frame.bottom - frame.top)
    }
}

/// State.
impl Window {
    /// Shows the window in front of the others.
    pub fn activate(self) {
        unsafe {
            ShowWindow(self.0, if self.is_minimized() { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(self.0);
        }
    }

    pub fn is_minimized(self) -> bool {
        unsafe { IsIconic(self.0) != 0 }
    }

    pub fn set_visible(self, visible: bool) {
        unsafe { ShowWindow(self.0, if visible { SW_SHOWNA } else { SW_HIDE }) };
    }

    pub fn set_enabled(self, enabled: bool) {
        unsafe { EnableWindow(self.0, i32::from(enabled)) };
    }

    pub fn focus(self) {
        unsafe { SetFocus(self.0) };
    }

    pub fn has_focus(self) -> bool {
        unsafe { GetFocus() == self.0 }
    }

    pub fn destroy(self) {
        unsafe { DestroyWindow(self.0) };
    }

    /// The top-level window this one is in.
    pub fn root(self) -> Self {
        Self(unsafe { GetAncestor(self.0, GA_ROOT) })
    }

    pub fn set_text(self, text: &str) {
        unsafe { SetWindowTextW(self.0, wide(text).as_ptr()) };
    }

    pub fn text(self) -> String {
        let mut buffer = vec![0u16; unsafe { GetWindowTextLengthW(self.0) } as usize + 1];
        let length = unsafe { GetWindowTextW(self.0, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(&buffer[..length as usize])
    }

    pub(super) fn set_font(self, font: &Font) {
        unsafe { self.send(WM_SETFONT, font.raw() as usize, 1) };
    }

    /// Asks for an `Event::Paint`, once nothing else happens.
    pub fn redraw(self) {
        unsafe { InvalidateRect(self.0, std::ptr::null(), 0) };
    }

    /// Same as `redraw`, without waiting.
    pub fn redraw_now(self) {
        self.redraw();
        unsafe { UpdateWindow(self.0) };
    }
}

/// Events.
impl Window {
    /// Repeats `Event::Timer` until `stop_timer`. Starts again from zero if it was running.
    pub fn start_timer(self, milliseconds: u32) {
        unsafe { SetTimer(self.0, TIMER, milliseconds, None) };
    }

    pub fn stop_timer(self) {
        unsafe { KillTimer(self.0, TIMER) };
    }

    /// Keeps receiving mouse events outside of the window, until the button is released.
    pub fn capture_mouse(self) {
        unsafe { SetCapture(self.0) };
    }

    /// Sends `Event::Command` to the parent, with the identifier of this window.
    pub fn notify_parent(self) {
        unsafe {
            let command = self.id() as usize | (EN_CHANGE as usize) << 16;
            Self(GetParent(self.0)).send(WM_COMMAND, command, self.0 as isize);
        }
    }

    pub(super) fn id(self) -> u16 {
        unsafe { GetDlgCtrlID(self.0) as u16 }
    }

    pub fn waker(self) -> Waker {
        Waker::new(self)
    }

    /// # Safety
    /// The parameters must be those `message` expects.
    pub(super) unsafe fn send(self, message: u32, wparam: usize, lparam: isize) -> isize {
        SendMessageW(self.0, message, wparam, lparam)
    }
}
