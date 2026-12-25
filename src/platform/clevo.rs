//! Raw access to the embedded controller of Clevo laptops, through `InsydeDCHU.dll`.
//!
//! The DLL and its kernel driver come with Clevo's "ControlCenter 3.0 Driver" package.

use std::ffi::CStr;

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use super::{last_error, wide};

/// Absolute path in a folder only administrators can change, as this app may run elevated.
const LIBRARY: &str = r"C:\Program Files (x86)\ControlCenter\InsydeDCHU.dll";

/// The DLL does not document its sizes: leave plenty of room.
const BUFFER_SIZE: usize = 4096;

type GetBuffer = unsafe extern "C" fn(command: i32, buffer: *mut u8) -> i32;
type SetData = unsafe extern "C" fn(command: i32, buffer: *const u8, length: i32) -> i32;
type ReadSettings = unsafe extern "C" fn(page: i32, offset: i32, length: i32, buffer: *mut u8) -> i32;
type WriteSettings = unsafe extern "C" fn(page: i32, offset: i32, length: i32, buffer: *const u8) -> i32;

/// Place of a value that Clevo's software remembers across restarts.
#[derive(Clone, Copy)]
pub struct SavedValue {
    pub page: i32,
    pub offset: i32,
}

pub struct Controller {
    library: HMODULE,
    get_buffer: GetBuffer,
    set_data: SetData,
    read_settings: ReadSettings,
    write_settings: WriteSettings,
}

impl Controller {
    #[allow(clippy::missing_transmute_annotations)] // The source type is always FARPROC's.
    pub fn open() -> Result<Self, String> {
        unsafe {
            let library = LoadLibraryW(wide(LIBRARY).as_ptr());
            if library.is_null() {
                return Err(last_error("Clevo driver not found"));
            }
            let function = |name: &CStr| {
                GetProcAddress(library, name.as_ptr().cast()).ok_or_else(|| last_error("Unexpected Clevo driver"))
            };
            // SAFETY: the signatures are those used by Clevo's own app.
            Ok(Self {
                library,
                get_buffer: std::mem::transmute(function(c"GetDCHU_Data_Buffer")?),
                set_data: std::mem::transmute(function(c"SetDCHU_Data")?),
                read_settings: std::mem::transmute(function(c"ReadAppSettings")?),
                write_settings: std::mem::transmute(function(c"WriteAppSettings")?),
            })
        }
    }

    /// Answer to a command.
    pub fn read(&self, command: i32) -> [u8; BUFFER_SIZE] {
        let mut buffer = [0; BUFFER_SIZE];
        unsafe { (self.get_buffer)(command, buffer.as_mut_ptr()) };
        buffer
    }

    pub fn send(&self, command: i32, data: [u8; 4]) {
        unsafe { (self.set_data)(command, data.as_ptr(), data.len() as i32) };
    }

    pub fn load(&self, SavedValue { page, offset }: SavedValue) -> u8 {
        let mut buffer = [0; BUFFER_SIZE];
        unsafe { (self.read_settings)(page, offset, 1, buffer.as_mut_ptr()) };
        buffer[0]
    }

    pub fn save(&self, SavedValue { page, offset }: SavedValue, value: u8) {
        unsafe { (self.write_settings)(page, offset, 1, [value, 0, 0, 0].as_ptr()) };
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.library) };
    }
}
