use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

/// Closes a kernel object when dropped.
pub struct Handle(HANDLE);

impl Handle {
    /// `None` if it is null, as after a failure.
    ///
    /// # Safety
    /// Nothing else may close it.
    pub unsafe fn new(handle: HANDLE) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
