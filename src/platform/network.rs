//! Traffic of each process, from the event stream behind Resource Monitor.
//!
//! Windows sends an event per transfer, for TCP and UDP. Needs administrator rights.

use std::collections::HashMap;
use std::sync::Mutex;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Diagnostics::Etw::*;

use super::wide;

/// Sessions outlive a crashed program, and are then found again by name.
const SESSION: &str = if cfg!(debug_assertions) { "ControlCenterNetworkDebug" } else { "ControlCenterNetwork" };
/// Microsoft-Windows-Kernel-Network.
const PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const KEYWORD_IPV4: u64 = 0x10;
const KEYWORD_IPV6: u64 = 0x20;

/// Bytes, without those staying on this computer.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

static TRAFFIC: Mutex<Option<HashMap<u32, Traffic>>> = Mutex::new(None);

/// Session settings, followed by room for its name.
#[repr(C)]
struct Properties {
    settings: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

impl Properties {
    fn new() -> Self {
        let mut properties: Self = unsafe { std::mem::zeroed() };
        properties.settings.Wnode.BufferSize = size_of::<Self>() as u32;
        properties.settings.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        properties.settings.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        // In kilobytes and seconds.
        properties.settings.BufferSize = 64;
        properties.settings.FlushTimer = 1;
        properties.settings.LoggerNameOffset = std::mem::offset_of!(Self, name) as u32;
        properties
    }
}

/// Starts counting. Does nothing without administrator rights.
pub fn start() {
    stop();
    let name = wide(SESSION);
    unsafe {
        let mut session: CONTROLTRACE_HANDLE = std::mem::zeroed();
        let mut properties = Properties::new();
        if StartTraceW(&mut session, name.as_ptr(), (&raw mut properties).cast()) != ERROR_SUCCESS {
            return;
        }
        let keywords = KEYWORD_IPV4 | KEYWORD_IPV6;
        let (enable, level) = (EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8);
        EnableTraceEx2(session, &PROVIDER, enable, level, keywords, 0, 0, std::ptr::null());
    }
    std::thread::spawn(|| unsafe {
        let mut name = wide(SESSION);
        let mut source: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        source.LoggerName = name.as_mut_ptr();
        source.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        source.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = OpenTraceW(&mut source);
        // Returns once the session stops.
        ProcessTrace(&trace, 1, std::ptr::null(), std::ptr::null());
        CloseTrace(trace);
    });
}

pub fn stop() {
    unsafe {
        let session = std::mem::zeroed();
        let mut properties = Properties::new();
        ControlTraceW(session, wide(SESSION).as_ptr(), (&raw mut properties).cast(), EVENT_TRACE_CONTROL_STOP);
    }
}

/// Traffic by PID since the previous call.
pub fn take() -> HashMap<u32, Traffic> {
    TRAFFIC.lock().ok().and_then(|mut traffic| traffic.take()).unwrap_or_default()
}

unsafe extern "system" fn on_event(event: *mut EVENT_RECORD) {
    let event = &*event;
    if event.UserData.is_null() {
        return;
    }
    let data = std::slice::from_raw_parts(event.UserData.cast::<u8>(), event.UserDataLength as usize);
    if let (Some((pid, new)), Ok(mut traffic)) = (parse(event.EventHeader.EventDescriptor.Id, data), TRAFFIC.lock()) {
        let total = traffic.get_or_insert_default().entry(pid).or_default();
        total.received += new.received;
        total.sent += new.sent;
    }
}

/// Reads an event: PID, size, then the two addresses.
fn parse(id: u16, data: &[u8]) -> Option<(u32, Traffic)> {
    let number = |offset: usize| Some(u32::from_le_bytes(data.get(offset..offset + 4)?.try_into().ok()?));
    let (is_sent, is_local) = match id {
        // TCP then UDP.
        10 | 42 => (true, *data.get(8)? == 127),
        11 | 43 => (false, *data.get(8)? == 127),
        26 | 58 => (true, is_loopback_v6(data.get(8..24)?)),
        27 | 59 => (false, is_loopback_v6(data.get(8..24)?)),
        _ => return None,
    };
    if is_local {
        return None;
    }
    let (pid, size) = (number(0)?, u64::from(number(4)?));
    let traffic = if is_sent { Traffic { received: 0, sent: size } } else { Traffic { received: size, sent: 0 } };
    Some((pid, traffic))
}

fn is_loopback_v6(address: &[u8]) -> bool {
    address[..15].iter().all(|&byte| byte == 0) && address[15] == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(pid: u32, size: u32, address: &[u8]) -> Vec<u8> {
        [&pid.to_le_bytes(), &size.to_le_bytes(), address].concat()
    }

    #[test]
    fn parses_transfers() {
        let (v4, v6) = (event(7, 1500, &[1, 2, 3, 4]), event(7, 1500, &[9; 16]));
        let (sent, received) = (Traffic { received: 0, sent: 1500 }, Traffic { received: 1500, sent: 0 });
        assert_eq!([10, 42].map(|id| parse(id, &v4)), [Some((7, sent)); 2]);
        assert_eq!([11, 43].map(|id| parse(id, &v4)), [Some((7, received)); 2]);
        assert_eq!((parse(26, &v6), parse(59, &v6)), (Some((7, sent)), Some((7, received))));
        // A connection attempt, and truncated data.
        assert_eq!((parse(12, &v4), parse(10, &v4[..6])), (None, None));
    }

    #[test]
    fn ignores_local_transfers() {
        assert_eq!(parse(10, &event(7, 1500, &[127, 0, 0, 1])), None);
        let mut loopback = [0; 16];
        loopback[15] = 1;
        assert_eq!(parse(27, &event(7, 1500, &loopback)), None);
    }

    #[test]
    #[ignore = "needs administrator rights and the internet"]
    fn measures_a_download() {
        const SIZE: u64 = 20_000_000;
        start();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let url = format!("https://speed.cloudflare.com/__down?bytes={SIZE}");
        let mut curl = std::process::Command::new("curl").args(["-s", "-o", "NUL", &url]).spawn().unwrap();
        let pid = curl.id();
        curl.wait().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let traffic = take();
        stop();
        let total: u64 = traffic.values().map(|traffic| traffic.received).sum();
        println!("curl: {:?}, every process received: {total}", traffic.get(&pid));
        assert!((SIZE..SIZE * 11 / 10).contains(&traffic[&pid].received));
    }
}
