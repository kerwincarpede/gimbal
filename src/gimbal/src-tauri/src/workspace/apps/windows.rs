use std::mem::size_of;

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE},
        Globalization::{CSTR_EQUAL, CompareStringOrdinal},
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::PWSTR,
};

use crate::runtime::action::AppId;

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: Each handle was returned successfully by a Win32 call and
        // is closed once here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn same_path(left: &str, right: &str) -> bool {
    let wide = |path: &str| path.replace('/', "\\").encode_utf16().collect::<Vec<_>>();
    // SAFETY: The slices back the UTF-16 strings for this call.
    unsafe { CompareStringOrdinal(&wide(left), &wide(right), true) == CSTR_EQUAL }
}

pub(super) fn is_running(app: &AppId) -> bool {
    let Some(session) = session_of(std::process::id()) else {
        return false;
    };
    // SAFETY: This asks for the process list, where the second parameter is ignored.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let snapshot = ProcessHandle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..PROCESSENTRY32W::default()
    };
    let mut buffer = vec![0; 32_768];
    // SAFETY: The snapshot is held open and the output entry is initialised
    // with the required structure size for both calls.
    let mut found = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while found.is_ok() {
        let pid = entry.th32ProcessID;
        if session_of(pid) == Some(session) && process_matches(pid, app, &mut buffer) {
            return true;
        }
        found = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    false
}

fn session_of(pid: u32) -> Option<u32> {
    let mut session = 0;
    // SAFETY: The session pointer refers to a live u32 for this call.
    unsafe { ProcessIdToSessionId(pid, &mut session) }.ok()?;
    Some(session)
}

pub(in crate::workspace) fn process_matches(pid: u32, app: &AppId, buffer: &mut [u16]) -> bool {
    // SAFETY: The PID comes from an enumerated process. Processes which
    // exited in the meantime or deny access are skipped.
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let handle = ProcessHandle(handle);
    let mut size = buffer.len() as u32;
    let output = PWSTR(buffer.as_mut_ptr());

    // SAFETY: The process handle is held open and size is the capacity of
    // the output buffer, measured in UTF-16 code units.
    match app {
        AppId::Exe { path } => {
            let result = unsafe {
                QueryFullProcessImageNameW(handle.0, PROCESS_NAME_WIN32, output, &mut size)
            };
            result.is_ok()
                && String::from_utf16(&buffer[..size as usize])
                    .is_ok_and(|running| same_path(path, &running))
        }
        AppId::Aumid { id } => {
            let result = unsafe { GetApplicationUserModelId(handle.0, &mut size, Some(output)) };
            result == ERROR_SUCCESS
                && buffer[..size as usize]
                    .strip_suffix(&[0])
                    .is_some_and(|running| running.iter().copied().eq(id.encode_utf16()))
        }
        _ => false,
    }
}
