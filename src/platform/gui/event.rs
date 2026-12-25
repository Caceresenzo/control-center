//! What happens to a window, and the code reacting to it.

use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{ScreenToClient, HDC};
use windows_sys::Win32::UI::Controls::{NMHDR, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::message_loop::WM_WAKE;
use super::tray_icon::{taskbar_created, WM_TRAY};
use super::{appearance, canvas, Canvas, Point, Window};

pub(super) type Procedure = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Reacts to what happens to a window.
///
/// Events can come while another is being handled, for example when it opens a dialog or changes a
/// control: nothing may stay borrowed meanwhile.
pub trait Handler {
    fn event(&self, event: Event);

    /// The user wants to close the window.
    fn close(&self, window: Window) {
        window.destroy();
    }

    /// Shape of the mouse at this point. `None` for the normal one.
    fn cursor(&self, _at: Point) -> Option<Cursor> {
        None
    }
}

pub enum Event<'a> {
    /// Only for `Window::canvas`, to be drawn in full.
    Paint(&'a Canvas),
    Resized,
    /// The control with this identifier was clicked or changed.
    Command(u16),
    /// To pass on to the lists and trees of the window.
    Notify(&'a Notification<'a>),
    Timer,
    /// The left button was pressed.
    Pressed(Point),
    Released,
    MouseMoved(Point),
    MouseLeft,
    /// `delta` is `SCROLL_NOTCH` for each notch of the wheel, positive upwards. Touchpads send less at a time.
    Scrolled {
        at: Point,
        delta: i32,
    },
    /// Another window took the mouse after `Window::capture_mouse`.
    CaptureLost,
    /// The window is now on a screen with another resolution, and is about to be resized for it.
    DpiChanged,
    /// The user chose the light or the dark theme.
    ThemeChanged,
    Destroyed,

    /// Someone used the `Waker` of this window.
    Woken,
    Tray(TrayClick),
    /// Explorer restarted: tray icons must be added again.
    TaskbarCreated,
    /// The computer woke up from sleep or hibernation.
    Resumed,
    /// A monitor was added, removed or reconfigured.
    DisplayChanged,
    /// The user is logging off, or turning the computer off.
    SessionEnding,
}

impl Event<'_> {
    pub const SCROLL_NOTCH: i32 = WHEEL_DELTA as i32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrayClick {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy)]
pub enum Cursor {
    Arrow,
    Move,
    ResizeHorizontally,
}

/// Message of a list or tree to its parent, which may expect an answer.
pub struct Notification<'a> {
    /// Start of a larger structure, which depends on the code.
    header: *mut NMHDR,
    pub(super) answer: Cell<LRESULT>,
    lifetime: PhantomData<&'a mut NMHDR>,
}

impl Notification<'_> {
    pub(super) fn is_from(&self, control: Window) -> bool {
        // SAFETY: only `dispatch` creates notifications, from the pointer given by Windows.
        unsafe { (*self.header).hwndFrom == control.0 }
    }

    pub(super) fn code(&self) -> u32 {
        // SAFETY: as above.
        unsafe { (*self.header).code }
    }

    /// The whole structure.
    ///
    /// # Safety
    /// `T` must be the one that goes with `code`.
    pub(super) unsafe fn content<T>(&self) -> *mut T {
        self.header.cast()
    }
}

/// What a window with a handler points to.
struct Attached {
    handler: Rc<dyn Handler>,
    is_mouse_inside: Cell<bool>,
}

pub(super) fn attach(window: Window, handler: Rc<dyn Handler>) {
    let attached = Rc::new(Attached { handler, is_mouse_inside: Cell::new(false) });
    // The window owns this reference, until `detach`.
    set_attached(window.0, Rc::into_raw(attached));
}

fn detach(window: HWND) {
    set_attached(window, std::ptr::null());
}

fn set_attached(window: HWND, new: *const Attached) {
    unsafe {
        let previous = SetWindowLongPtrW(window, GWLP_USERDATA, new as isize) as *const Attached;
        if !previous.is_null() {
            drop(Rc::from_raw(previous));
        }
    }
}

/// Returns a reference of its own, as handling a message may destroy the window.
unsafe fn attached(window: HWND) -> Option<Rc<Attached>> {
    let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Attached;
    if pointer.is_null() {
        return None;
    }
    Rc::increment_strong_count(pointer);
    Some(Rc::from_raw(pointer))
}

/// For windows made of controls.
pub(super) unsafe extern "system" fn container_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => appearance::erase(Window(window), wparam as HDC),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => appearance::control_colors(wparam as HDC),
        _ => dispatch(window, message, wparam, lparam),
    }
}

/// For windows drawn by their handler.
pub(super) unsafe extern "system" fn canvas_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Everything is drawn at once.
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            if let Some(attached) = attached(window) {
                canvas::paint(Window(window), |canvas| attached.handler.event(Event::Paint(canvas)));
                return 0;
            }
        }
        _ => {}
    }
    dispatch(window, message, wparam, lparam)
}

/// Turns a message into an event.
unsafe fn dispatch(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let default = || DefWindowProcW(window, message, wparam, lparam);
    let Some(attached) = attached(window) else { return default() };
    let handler = &attached.handler;
    let position = Point { x: i32::from(lparam as i16), y: i32::from((lparam >> 16) as i16) };
    let mut result = 0;
    match message {
        WM_SIZE if wparam as u32 != SIZE_MINIMIZED => handler.event(Event::Resized),
        WM_COMMAND if matches!((wparam >> 16) as u32, BN_CLICKED | EN_CHANGE) => {
            handler.event(Event::Command(wparam as u16));
        }
        // From a slider.
        WM_HSCROLL if lparam != 0 => handler.event(Event::Command(Window(lparam as HWND).id())),
        WM_NOTIFY => {
            let header = lparam as *mut NMHDR;
            let notification = Notification { header, answer: Cell::new(0), lifetime: PhantomData };
            handler.event(Event::Notify(&notification));
            result = notification.answer.get();
        }
        WM_TIMER => handler.event(Event::Timer),
        WM_LBUTTONDOWN => handler.event(Event::Pressed(position)),
        WM_LBUTTONUP => {
            handler.event(Event::Released);
            ReleaseCapture();
        }
        WM_MOUSEMOVE => {
            handler.event(Event::MouseMoved(position));
            if !attached.is_mouse_inside.replace(true) {
                track_mouse_leave(window);
            }
        }
        WM_MOUSELEAVE => {
            attached.is_mouse_inside.set(false);
            handler.event(Event::MouseLeft);
        }
        WM_MOUSEWHEEL => {
            // Unlike the other mouse messages, this one is relative to the screen.
            let at = to_client(window, POINT { x: position.x, y: position.y });
            handler.event(Event::Scrolled { at, delta: i32::from((wparam >> 16) as i16) });
        }
        WM_CAPTURECHANGED => handler.event(Event::CaptureLost),
        WM_SETCURSOR if wparam as HWND == window => {
            let mut position = POINT { x: 0, y: 0 };
            GetCursorPos(&mut position);
            let Some(cursor) = handler.cursor(to_client(window, position)) else { return default() };
            show_cursor(cursor);
            result = 1;
        }
        WM_DPICHANGED => {
            handler.event(Event::DpiChanged);
            Window(window).set_position((*(lparam as *const RECT)).into(), 0);
        }
        _ if appearance::is_change(message, lparam) => {
            appearance::refresh();
            handler.event(Event::ThemeChanged);
        }
        WM_CLOSE => handler.close(Window(window)),
        WM_NCDESTROY => {
            handler.event(Event::Destroyed);
            detach(window);
            return default();
        }
        WM_WAKE => handler.event(Event::Woken),
        WM_TRAY => match lparam as u32 {
            WM_LBUTTONUP => handler.event(Event::Tray(TrayClick::Left)),
            WM_MBUTTONUP => handler.event(Event::Tray(TrayClick::Middle)),
            WM_RBUTTONUP => handler.event(Event::Tray(TrayClick::Right)),
            _ => {}
        },
        WM_POWERBROADCAST if wparam as u32 == PBT_APMRESUMEAUTOMATIC => {
            handler.event(Event::Resumed);
            result = 1;
        }
        WM_DISPLAYCHANGE => handler.event(Event::DisplayChanged),
        WM_ENDSESSION if wparam != 0 => handler.event(Event::SessionEnding),
        _ if message == taskbar_created() => handler.event(Event::TaskbarCreated),
        _ => return default(),
    }
    result
}

unsafe fn to_client(window: HWND, mut position: POINT) -> Point {
    ScreenToClient(window, &mut position);
    position.into()
}

/// Asks for one WM_MOUSELEAVE.
unsafe fn track_mouse_leave(window: HWND) {
    let size = size_of::<TRACKMOUSEEVENT>() as u32;
    let mut tracking = TRACKMOUSEEVENT { cbSize: size, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
    TrackMouseEvent(&mut tracking);
}

pub(super) fn show_cursor(cursor: Cursor) {
    let shape = match cursor {
        Cursor::Arrow => IDC_ARROW,
        Cursor::Move => IDC_SIZEALL,
        Cursor::ResizeHorizontally => IDC_SIZEWE,
    };
    unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), shape)) };
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct Recorder(RefCell<Vec<&'static str>>);

    impl Handler for Recorder {
        fn event(&self, event: Event) {
            let name = match event {
                Event::Command(7) => "command",
                Event::Timer => "timer",
                Event::MouseMoved(Point { x: -2, y: 5 }) => "moved",
                Event::Destroyed => "destroyed",
                _ => return,
            };
            self.0.borrow_mut().push(name);
        }
    }

    #[test]
    fn delivers_events_until_the_window_is_destroyed() {
        let (window, recorder) = (Window::hidden("ControlCenterEventTest"), Rc::new(Recorder::default()));
        window.attach(recorder.clone());
        assert_eq!(Rc::strong_count(&recorder), 2);
        unsafe {
            window.send(WM_COMMAND, 7, 0);
            // A button that only got the focus.
            window.send(WM_COMMAND, 7 | (BN_SETFOCUS as usize) << 16, 0);
            window.send(WM_TIMER, 1, 0);
            window.send(WM_MOUSEMOVE, 0, 0x0005_FFFE);
            // Closes unless told otherwise.
            window.send(WM_CLOSE, 0, 0);
        }
        assert_eq!(*recorder.0.borrow(), ["command", "timer", "moved", "destroyed"]);
        assert_eq!(Rc::strong_count(&recorder), 1);
    }
}
