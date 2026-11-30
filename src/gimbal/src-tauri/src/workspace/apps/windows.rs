//! Matches running Windows apps by executable path or AUMID, and lists the
//! apps in the shell's Apps folder, the list Start shows.

use std::{ffi::c_void, mem::size_of, path::Path, thread};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE},
        Globalization::{CSTR_EQUAL, CompareStringOrdinal},
        Storage::{
            EnhancedStorage::PKEY_Link_TargetParsingPath,
            Packaging::Appx::GetApplicationUserModelId,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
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
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
            KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
            SIGDN_PARENTRELATIVEPARSING,
        },
    },
    core::{Interface, PWSTR},
};

use crate::runtime::action::AppId;

use super::{InstalledApp, is_helper};

/// The most Apps folder entries read, so a damaged folder cannot stall a request.
const MAX_ENTRIES: usize = 5000;

/// One entry of the shell's Apps folder.
struct ShellEntry {
    name: String,
    /// The entry's name inside the Apps folder: an AUMID for packaged apps,
    /// which `shell:AppsFolder\<name>` opens.
    parsing: String,
    /// The program a desktop app's Start shortcut points at.
    target: Option<String>,
}

/// The apps Start lists. Desktop apps are listed by their executable, so a
/// running copy is recognised and its windows found again; packaged apps by
/// their AUMID.
pub(super) fn installed() -> Vec<InstalledApp> {
    apps_folder()
        .into_iter()
        .filter_map(|entry| {
            let app = entry_app(&entry)?;
            let helper = match &app {
                AppId::Exe { path } => is_helper_program(path),
                _ => false,
            };
            (!helper && !is_helper(&entry.name)).then_some(InstalledApp {
                name: entry.name,
                app,
            })
        })
        .collect()
}

/// The ID an Apps folder entry launches by, or `None` for entries such as
/// links to websites and documents.
fn entry_app(entry: &ShellEntry) -> Option<AppId> {
    if let Some(target) = &entry.target
        && is_program(target)
        && Path::new(target).is_file()
    {
        return Some(AppId::Exe {
            path: target.clone(),
        });
    }
    is_package_aumid(&entry.parsing).then(|| AppId::Aumid {
        id: entry.parsing.clone(),
    })
}

/// Whether `path` is an absolute path to an executable.
fn is_program(path: &str) -> bool {
    let bytes = path.as_bytes();
    let absolute = (bytes.len() > 3 && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/'))
        || path.starts_with("\\\\");
    absolute && path.to_lowercase().ends_with(".exe")
}

/// Whether an executable is an uninstaller or setup helper.
fn is_helper_program(path: &str) -> bool {
    let file = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    file.starts_with("unins") || file.starts_with("uninst") || file == "setup.exe"
}

/// Whether `name` has the `PackageFamilyName!AppId` shape of a packaged app.
fn is_package_aumid(name: &str) -> bool {
    name.split_once('!').is_some_and(|(family, app)| {
        !family.is_empty() && !app.is_empty() && !name.contains(['\\', '/', ':'])
    })
}

pub(super) fn check(apps: &[AppId]) -> Vec<bool> {
    let packaged: Vec<String> = if apps.iter().any(|app| matches!(app, AppId::Aumid { .. })) {
        apps_folder()
            .into_iter()
            .map(|entry| entry.parsing.to_lowercase())
            .collect()
    } else {
        Vec::new()
    };
    apps.iter()
        .map(|app| match app {
            // A bare name such as `notepad.exe` is found on PATH at launch,
            // so only an absolute path can be checked here.
            AppId::Exe { path } if !Path::new(path).is_absolute() => true,
            AppId::Exe { path } => is_program(path) && Path::new(path).is_file(),
            AppId::Aumid { id } => packaged.contains(&id.to_lowercase()),
            _ => false,
        })
        .collect()
}

/// Reads the Apps folder on its own single-threaded COM apartment, since
/// shell folders expect one and the worker thread's apartment is unknown.
fn apps_folder() -> Vec<ShellEntry> {
    thread::spawn(|| {
        // SAFETY: Initialises COM for this new thread only, and uninitialises
        // it after every COM object below has been released.
        let initialised = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let entries = read_apps_folder().unwrap_or_default();
        if initialised {
            // SAFETY: Pairs the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
        entries
    })
    .join()
    .unwrap_or_default()
}

fn read_apps_folder() -> windows::core::Result<Vec<ShellEntry>> {
    // SAFETY: The known folder ID is a constant; the calls return owned
    // interfaces that are released when dropped.
    let folder: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }?;
    let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems) }?;
    let mut entries = Vec::new();
    while entries.len() < MAX_ENTRIES {
        let mut batch = [None];
        let mut fetched = 0u32;
        // SAFETY: The batch has room for the one item requested, and the
        // count points to a live u32.
        if unsafe { items.Next(&mut batch, Some(&raw mut fetched)) }.is_err() || fetched == 0 {
            break;
        }
        let Some(item) = batch[0].take() else {
            break;
        };
        // SAFETY: Each string is allocated by the shell and freed by `take`.
        let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }
            .ok()
            .and_then(|value| unsafe { take(value) });
        let parsing = unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }
            .ok()
            .and_then(|value| unsafe { take(value) });
        let (Some(name), Some(parsing)) = (name, parsing) else {
            continue;
        };
        let target = item.cast::<IShellItem2>().ok().and_then(|item| {
            // SAFETY: The property key is a constant; the string is freed by `take`.
            unsafe { item.GetString(&PKEY_Link_TargetParsingPath) }
                .ok()
                .and_then(|value| unsafe { take(value) })
        });
        entries.push(ShellEntry {
            name,
            parsing,
            target,
        });
    }
    Ok(entries)
}

/// Copies a string the shell allocated, then frees it.
///
/// # Safety
///
/// `value` must be null or a CoTaskMemAlloc'd, nul-terminated UTF-16 string
/// that nothing else frees.
unsafe fn take(value: PWSTR) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: Guaranteed by the caller.
    let text = unsafe { value.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(value.as_ptr() as *const c_void)) };
    text.filter(|text| !text.is_empty())
}

/// The ID that would launch process `pid` again: its AUMID when it is a
/// packaged app, otherwise its executable path.
pub(in crate::workspace) fn app_of_pid(pid: u32, buffer: &mut [u16]) -> Option<AppId> {
    // SAFETY: A process that exited or denies access is skipped.
    let handle =
        ProcessHandle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let output = PWSTR(buffer.as_mut_ptr());
    let mut size = buffer.len() as u32;
    // SAFETY: The handle is open and size is the buffer's capacity in UTF-16 units.
    if unsafe { GetApplicationUserModelId(handle.0, &mut size, Some(output)) } == ERROR_SUCCESS
        && let Some(id) = buffer[..size as usize].strip_suffix(&[0])
        && !id.is_empty()
    {
        return String::from_utf16(id).ok().map(|id| AppId::Aumid { id });
    }
    let mut size = buffer.len() as u32;
    // SAFETY: As above.
    unsafe { QueryFullProcessImageNameW(handle.0, PROCESS_NAME_WIN32, output, &mut size) }.ok()?;
    String::from_utf16(&buffer[..size as usize])
        .ok()
        .map(|path| AppId::Exe { path })
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_folder_entries_launch_by_program_or_package() {
        let entry = |parsing: &str, target: Option<&str>| ShellEntry {
            name: "App".into(),
            parsing: parsing.into(),
            target: target.map(Into::into),
        };
        assert_eq!(
            entry_app(&entry(
                "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
                None
            )),
            Some(AppId::Aumid {
                id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()
            })
        );
        // A desktop app's explicit ID is not a package, and a link to a
        // document or website launches nothing Gimbal can match.
        assert_eq!(entry_app(&entry("Chrome", None)), None);
        assert_eq!(entry_app(&entry("https://example.com", None)), None);
        assert_eq!(
            entry_app(&entry("Docs", Some("C:\\Missing\\readme.txt"))),
            None
        );
        assert!(is_program("C:\\Program Files\\App\\app.EXE"));
        assert!(!is_program("app.exe"));
        assert!(!is_program("C:\\Program Files\\App\\readme.txt"));
        assert!(is_helper_program("C:\\Program Files\\App\\unins000.exe"));
        assert!(!is_helper_program("C:\\Program Files\\App\\app.exe"));
        assert!(!is_package_aumid("{GUID}\\App\\x!y.exe"));
    }
}
