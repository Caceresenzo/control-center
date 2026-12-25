//! Programs, as the user knows them: by name, window and path.

use std::collections::HashSet;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::process::{self, Details};

/// Draws the windows of Store apps: its path says nothing about them.
const STORE_HOST: &str = "applicationframehost.exe";

#[derive(Clone)]
pub struct OpenProgram {
    pub path: String,
    /// Title of one of its windows. `None` for those running in the background.
    pub title: Option<String>,
}

/// Programs of this session: first those with a window, then the others. Without duplicates,
/// this program, nor the background ones of Windows.
pub fn open() -> Vec<OpenProgram> {
    let mut windows: Vec<(u32, String)> = Vec::new();
    unsafe { EnumWindows(Some(add_window), &raw mut windows as LPARAM) };
    let windows = windows.into_iter().map(|(pid, title)| (pid, Some(title)));
    let background = process::in_session().into_iter().map(|process| (process.pid, None));
    let system_folder = std::env::var("SystemRoot").unwrap_or_default().to_lowercase() + "\\";

    let mut known = HashSet::new();
    let mut programs: Vec<OpenProgram> = Vec::new();
    for (pid, title) in windows.chain(background).filter(|(pid, _)| *pid != std::process::id()) {
        let Some(path) = Details::read(pid).path else { continue };
        let lowercase = path.to_lowercase();
        let is_system = title.is_none() && lowercase.starts_with(&system_folder);
        if !is_system && file_name(&lowercase) != STORE_HOST && known.insert(lowercase) {
            programs.push(OpenProgram { path, title });
        }
    }
    programs.sort_by_key(|program| (program.title.is_none(), file_name(&program.path).to_lowercase()));
    programs
}

/// Whether a program is the one meant by `pattern`: its name or, with a `\`, part of its path.
pub fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, path) = (pattern.to_lowercase(), path.to_lowercase());
    if pattern.contains('\\') {
        return path.contains(&pattern);
    }
    let name = file_name(&path);
    !pattern.is_empty() && (name == pattern || name.strip_suffix(".exe") == Some(&pattern))
}

/// Last part of a path.
pub fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

unsafe extern "system" fn add_window(window: HWND, windows: LPARAM) -> BOOL {
    let windows = &mut *(windows as *mut Vec<(u32, String)>);
    let mut title = [0u16; 256];
    let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
    let is_tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
    // Hidden by Windows itself, such as suspended Store apps.
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
    if IsWindowVisible(window) != 0 && length > 0 && !is_tool && cloaked == 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        windows.push((pid, String::from_utf16_lossy(&title[..length as usize])));
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_names() {
        assert_eq!([r"C:\a\b.exe", "b.exe", ""].map(file_name), ["b.exe", "b.exe", ""]);
    }

    #[test]
    fn lists_each_program_once() {
        let programs = open();
        let mut paths: Vec<String> = programs.iter().map(|program| program.path.to_lowercase()).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), programs.len());
        assert!(programs.iter().all(|program| program.path.contains('\\') && program.title.as_deref() != Some("")));
    }

    #[test]
    fn matches_names_and_folders() {
        const GAME: &str = r"D:\Steam\steamapps\common\Portal 2\Portal2.exe";
        for pattern in [GAME, "portal2.exe", "Portal2", r"\steamapps\common\", r"D:\Steam\"] {
            assert!(matches(pattern, GAME), "{pattern}");
        }
        for pattern in ["portal", "steam", "common", r"\epic games\", ""] {
            assert!(!matches(pattern, GAME), "{pattern}");
        }
    }
}
