//! Windows' own dialogs to choose a file or a folder.

use std::ffi::c_void;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::*;

use super::Window;
use crate::platform::{from_wide, wide};

pub fn choose_program(owner: Window) -> Option<String> {
    let mut path = [0u16; 1024];
    // Pairs of a name and a pattern, ended by an empty string.
    let filter = [wide("Programs"), wide("*.exe"), vec![0]].concat();
    unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = owner.0;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.Flags = OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        (GetOpenFileNameW(&mut dialog) != 0).then(|| from_wide(path.as_ptr()))
    }
}

/// The one where a path can be typed or pasted, unlike `SHBrowseForFolder`.
pub fn choose_folder(owner: Window, title: &str) -> Option<String> {
    unsafe {
        // Harmless if already done.
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut created = std::ptr::null_mut();
        let (class, interface) = (&FILE_OPEN_DIALOG, &IID_FILE_OPEN_DIALOG);
        if CoCreateInstance(class, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, interface, &mut created) < 0 {
            return None;
        }
        let dialog = Com(created.cast::<Interface<FileDialogFunctions>>());
        let (this, functions) = (dialog.0.cast(), (*dialog.0).functions);
        ((*functions).set_options)(this, FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
        ((*functions).set_title)(this, wide(title).as_ptr());
        // Also fails when the user cancels.
        if ((*functions).show)(this, owner.0) < 0 {
            return None;
        }
        let mut item = std::ptr::null_mut();
        if ((*functions).get_result)(this, &mut item) < 0 {
            return None;
        }
        let item = Com(item.cast::<Interface<ShellItemFunctions>>());
        let mut name = std::ptr::null_mut();
        if ((*(*item.0).functions).get_display_name)(item.0.cast(), SIGDN_FILESYSPATH, &mut name) < 0 {
            return None;
        }
        let path = from_wide(name);
        CoTaskMemFree(name.cast());
        Some(path)
    }
}

// windows-sys has no COM interfaces. These follow the declarations of shobjidl_core.h.

const FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xdc1c5a9c_e88a_4dde_a5a1_60f82a20aef7);
const IID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);

type This = *mut c_void;
type Unused = usize;

/// An object starts with a pointer to its table of functions.
#[repr(C)]
struct Interface<F> {
    functions: *const F,
}

/// `IUnknown`, with which every table starts.
#[repr(C)]
struct UnknownFunctions {
    query_interface: Unused,
    add_ref: Unused,
    release: unsafe extern "system" fn(This) -> u32,
}

/// `IFileOpenDialog`, up to the last function used.
#[repr(C)]
struct FileDialogFunctions {
    unknown: UnknownFunctions,
    show: unsafe extern "system" fn(This, HWND) -> i32,
    file_types_and_events: [Unused; 5],
    set_options: unsafe extern "system" fn(This, u32) -> i32,
    options_folders_and_names: [Unused; 7],
    set_title: unsafe extern "system" fn(This, *const u16) -> i32,
    labels: [Unused; 2],
    get_result: unsafe extern "system" fn(This, *mut This) -> i32,
}

/// `IShellItem`, up to the last function used.
#[repr(C)]
struct ShellItemFunctions {
    unknown: UnknownFunctions,
    handler_and_parent: [Unused; 2],
    get_display_name: unsafe extern "system" fn(This, i32, *mut *mut u16) -> i32,
}

/// Position of a function in its table, to check against the header.
const fn slot(offset: usize) -> usize {
    offset / size_of::<usize>()
}
const _: () = assert!(slot(std::mem::offset_of!(FileDialogFunctions, show)) == 3);
const _: () = assert!(slot(std::mem::offset_of!(FileDialogFunctions, set_options)) == 9);
const _: () = assert!(slot(std::mem::offset_of!(FileDialogFunctions, set_title)) == 17);
const _: () = assert!(slot(std::mem::offset_of!(FileDialogFunctions, get_result)) == 20);
const _: () = assert!(slot(std::mem::offset_of!(ShellItemFunctions, get_display_name)) == 5);

/// Releases a COM object when dropped.
struct Com<F>(*mut Interface<F>);

impl<F> Drop for Com<F> {
    fn drop(&mut self) {
        // SAFETY: every table starts with the functions of IUnknown.
        unsafe {
            let functions = (*self.0).functions.cast::<UnknownFunctions>();
            ((*functions).release)(self.0.cast());
        }
    }
}
