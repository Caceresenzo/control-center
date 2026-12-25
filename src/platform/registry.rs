//! Minimal registry access.

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::*;

use super::wide;

#[derive(Clone, Copy)]
pub enum Root {
    /// Settings of the user.
    CurrentUser,
    /// Settings of the computer, that only administrators can change.
    LocalMachine,
}

impl Root {
    fn raw(self) -> HKEY {
        match self {
            Self::CurrentUser => HKEY_CURRENT_USER,
            Self::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

pub fn read_u32(root: Root, key: &str, name: &str) -> Option<u32> {
    let bytes = read(root, key, name, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub fn write_u32(root: Root, key: &str, name: &str, value: u32) -> Result<(), String> {
    write(root, key, name, REG_DWORD, &value.to_le_bytes())
}

pub fn read_string(root: Root, key: &str, name: &str) -> Option<String> {
    read_strings(root, key, name, RRF_RT_REG_SZ)?.into_iter().next().or(Some(String::new()))
}

pub fn write_string(root: Root, key: &str, name: &str, value: &str) -> Result<(), String> {
    write(root, key, name, REG_SZ, &to_bytes(&wide(value)))
}

pub fn read_list(root: Root, key: &str, name: &str) -> Option<Vec<String>> {
    read_strings(root, key, name, RRF_RT_REG_MULTI_SZ)
}

/// Empty strings are left out, as they mark the end of the list.
pub fn write_list(root: Root, key: &str, name: &str, values: &[String]) -> Result<(), String> {
    let mut units: Vec<u16> = values.iter().filter(|value| !value.is_empty()).flat_map(|value| wide(value)).collect();
    units.push(0);
    write(root, key, name, REG_MULTI_SZ, &to_bytes(&units))
}

fn read_strings(root: Root, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<String>> {
    let bytes = read(root, key, name, kind)?;
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    Some(units.split(|&unit| unit == 0).filter(|text| !text.is_empty()).map(String::from_utf16_lossy).collect())
}

fn read(root: Root, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut size = 0;
    let query = |buffer: *mut u8, size: &mut u32| unsafe {
        let ignored = std::ptr::null_mut();
        RegGetValueW(root.raw(), key.as_ptr(), name.as_ptr(), kind, ignored, buffer.cast(), size) == ERROR_SUCCESS
    };
    if !query(std::ptr::null_mut(), &mut size) {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    if !query(buffer.as_mut_ptr(), &mut size) {
        return None;
    }
    buffer.truncate(size as usize);
    Some(buffer)
}

fn write(root: Root, key: &str, name: &str, kind: REG_VALUE_TYPE, bytes: &[u8]) -> Result<(), String> {
    let (key, name) = (wide(key), wide(name));
    let (data, length) = (bytes.as_ptr().cast(), bytes.len() as u32);
    match unsafe { RegSetKeyValueW(root.raw(), key.as_ptr(), name.as_ptr(), kind, data, length) } {
        ERROR_SUCCESS => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
    }
}

fn to_bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// Deletes a key with everything in it.
#[cfg(test)]
pub fn delete(root: Root, key: &str) {
    unsafe { RegDeleteTreeW(root.raw(), wide(key).as_ptr()) };
}
