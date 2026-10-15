use windows::Win32::{
    Foundation::CloseHandle,
    System::{
        ProcessStatus::GetModuleBaseNameW,
        Threading::{
            OpenProcess,
            PROCESS_QUERY_INFORMATION,
            PROCESS_VM_READ,
        },
    },
};

/// Executable name without ".exe". None for pid 0 or processes we can't open
/// (e.g. elevated ones).
pub fn process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }

    unsafe {
        let process = OpenProcess(
            PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
            false,
            pid,
        )
        .ok()?;

        let mut buffer = [0u16; 260];

        let length = GetModuleBaseNameW(
            process,
            None,
            &mut buffer,
        );

        CloseHandle(process).ok();

        if length == 0 {
            return None;
        }

        let name = String::from_utf16_lossy(&buffer[..length as usize]);

        Some(
            name.strip_suffix(".exe")
                .unwrap_or(&name)
                .to_string(),
        )
    }
}
