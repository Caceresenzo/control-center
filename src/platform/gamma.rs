//! Color curves of the graphics card.

use windows_sys::Win32::Graphics::Gdi::{
    CreateDCW, DeleteDC, EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
};
use windows_sys::Win32::UI::ColorSystem::SetDeviceGammaRamp;

/// Output for each level of red, green and blue.
pub type Ramp = [[u16; 256]; 3];

/// Sets the ramp of every monitor, or `fallback` where Windows refuses it.
pub fn set(ramp: &Ramp, fallback: &Ramp) {
    for device in monitors() {
        unsafe {
            let dc = CreateDCW(device.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null());
            if !dc.is_null() {
                if SetDeviceGammaRamp(dc, ramp.as_ptr().cast()) == 0 {
                    SetDeviceGammaRamp(dc, fallback.as_ptr().cast());
                }
                DeleteDC(dc);
            }
        }
    }
}

/// Names of the monitors in use, NUL-terminated.
fn monitors() -> Vec<[u16; 32]> {
    let mut monitors = Vec::new();
    unsafe {
        let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let mut index = 0;
        while EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) != 0 {
            if device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0 {
                monitors.push(device.DeviceName);
            }
            index += 1;
        }
    }
    monitors
}
