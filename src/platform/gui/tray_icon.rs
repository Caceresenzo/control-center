//! Icon in the notification area.

use std::sync::OnceLock;

use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Icon, Window};
use crate::platform::{copy_wide, wide};

/// Sent by the icon. `lparam` is the mouse message.
pub(super) const WM_TRAY: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
    /// Used by `data`.
    icon: Icon,
}

impl TrayIcon {
    /// `window` receives `Event::Tray` and `Event::TaskbarCreated`.
    pub fn new(window: Window, icon: Icon, tooltip: &str) -> Self {
        // When elevated, a message from the unelevated Explorer needs an opt-in.
        unsafe { ChangeWindowMessageFilterEx(window.0, taskbar_created(), MSGFLT_ALLOW, std::ptr::null_mut()) };
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = window.0;
        data.uID = ICON_ID;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = icon.0;
        copy_wide(&mut data.szTip, tooltip);
        let tray = Self { data, icon };
        tray.add();
        tray
    }

    /// To call again when the taskbar is created again.
    pub fn add(&self) {
        self.send(NIM_ADD);
    }

    pub fn remove(&self) {
        self.send(NIM_DELETE);
    }

    pub fn set_icon(&mut self, icon: Icon) {
        self.data.hIcon = icon.0;
        self.send(NIM_MODIFY);
        // Frees the previous one, no longer shown.
        self.icon = icon;
    }

    pub fn set_tooltip(&mut self, text: &str) {
        copy_wide(&mut self.data.szTip, text);
        self.send(NIM_MODIFY);
    }

    /// Shows a desktop notification.
    pub fn notify(&mut self, title: &str, text: &str) {
        copy_wide(&mut self.data.szInfoTitle, title);
        copy_wide(&mut self.data.szInfo, text);
        self.data.uFlags |= NIF_INFO;
        self.send(NIM_MODIFY);
        self.data.uFlags &= !NIF_INFO;
    }

    fn send(&self, message: NOTIFY_ICON_MESSAGE) {
        unsafe { Shell_NotifyIconW(message, &self.data) };
    }
}

/// Message sent by Explorer when the taskbar is (re)created.
pub(super) fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}
