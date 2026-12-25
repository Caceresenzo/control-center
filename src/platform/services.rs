//! Windows services.

use std::collections::HashMap;

use windows_sys::Win32::System::Services::*;

/// Program running most services, sometimes several in the same process.
pub const HOST: &str = "svchost.exe";

/// Names, as shown to the user, of the services running in each process, by PID.
pub fn by_process() -> HashMap<u32, Vec<String>> {
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ENUMERATE_SERVICE);
        if manager.is_null() {
            return HashMap::new();
        }
        let services = list(manager);
        CloseServiceHandle(manager);
        services
    }
}

unsafe fn list(manager: SC_HANDLE) -> HashMap<u32, Vec<String>> {
    let mut by_process: HashMap<u32, Vec<String>> = HashMap::new();
    // `u64` for alignment. This is the largest size Windows accepts.
    let mut buffer = vec![0u64; 256 * 1024 / 8];
    let mut resume = 0;
    loop {
        let (mut missing, mut count) = (0, 0);
        let is_complete = EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut missing,
            &mut count,
            &mut resume,
            std::ptr::null(),
        ) != 0;
        let services = buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
        for service in std::slice::from_raw_parts(services, count as usize) {
            let name = super::from_wide(service.lpDisplayName);
            by_process.entry(service.ServiceStatusProcess.dwProcessId).or_default().push(name);
        }
        // The next call continues where this one stopped, if there was not enough room.
        if is_complete || count == 0 {
            return by_process;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::process::Sampler;

    #[test]
    fn names_the_services_of_every_host() {
        let services = by_process();
        let processes = Sampler::default().sample();
        let hosts = processes.iter().filter(|process| process.name == HOST);
        let (named, unnamed): (Vec<_>, Vec<_>) = hosts.partition(|process| services.contains_key(&process.pid));
        // One may be starting or stopping right now.
        assert!(!named.is_empty() && unnamed.len() <= 2, "{} named, {} unnamed", named.len(), unnamed.len());
        assert!(!services.contains_key(&std::process::id()));
    }
}
