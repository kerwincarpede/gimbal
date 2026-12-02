//! Win32 work areas and non-activating window placement.

use std::{collections::HashSet, mem::size_of, thread, time::Duration};

use tauri::AppHandle;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC,
                HMONITOR, MONITORINFO, MONITORINFOEXW,
            },
        },
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        UI::WindowsAndMessaging::{
            EDD_GET_DEVICE_INTERFACE_NAME, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW,
            GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
            IsIconic, IsWindowVisible, IsZoomed, MONITORINFOF_PRIMARY, SWP_ASYNCWINDOWPOS,
            SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, PCWSTR},
};

use crate::{
    runtime::action::AppId,
    workspace::apps::{
        self,
        windows::{app_of_pid, process_matches},
    },
};

use super::{Display, Rect, RunningApp, Window, WindowAccess};

pub(in crate::workspace) struct Desktop(DPI_AWARENESS_CONTEXT);

impl Desktop {
    pub(in crate::workspace) fn open(_: &AppHandle) -> Result<Self, String> {
        // SAFETY: Set coordinate interpretation for this worker thread only.
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if previous.0.is_null() {
            return Err(
                "Windows could not select per-monitor DPI coordinates for placement.".into(),
            );
        }
        Ok(Self(previous))
    }

    pub(in crate::workspace) fn check_access(&self) -> Result<(), String> {
        Ok(())
    }

    /// The apps that own a normal top-level window, by the AUMID of a
    /// packaged app or the executable path otherwise, named as Start names
    /// them.
    pub(in crate::workspace) fn running_apps(&self) -> Vec<RunningApp> {
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: EnumWindows synchronously passes the live vector to its callback.
        if unsafe { EnumWindows(Some(collect_top), LPARAM(&raw mut windows as isize)) }.is_err() {
            return Vec::new();
        }
        let mut pids = HashSet::new();
        for window in windows {
            let mut pid = 0;
            // SAFETY: The output points to a live u32.
            unsafe { GetWindowThreadProcessId(window, Some(&raw mut pid)) };
            if pid != 0 && pid != std::process::id() && normal_window(window) {
                pids.insert(pid);
            }
        }
        let mut buffer = vec![0; 32_768];
        let running: Vec<AppId> = pids
            .into_iter()
            .filter_map(|pid| app_of_pid(pid, &mut buffer))
            .collect();
        if running.is_empty() {
            return Vec::new();
        }
        let names: std::collections::HashMap<String, String> = apps::installed()
            .into_iter()
            .map(|installed| (apps::identity_key(&installed.app), installed.name))
            .collect();
        running
            .into_iter()
            .map(|app| RunningApp {
                name: names
                    .get(&apps::identity_key(&app))
                    .cloned()
                    .unwrap_or_else(|| fallback_name(&app)),
                app,
            })
            .collect()
    }

    /// Names a window a capture lists: a visible, unowned, non-tool window
    /// with a title that is not minimised.
    pub(in crate::workspace) fn window_key(
        &self,
        (window, _, _): &(HWND, u32, String),
    ) -> Option<String> {
        normal_window(*window).then(|| format!("{:x}", window.0 as usize))
    }

    pub(in crate::workspace) fn displays(&self) -> Result<Vec<Display>, String> {
        let mut displays: Vec<Display> = Vec::new();
        // SAFETY: The callback runs synchronously with a pointer to this vector.
        let found = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(collect_display),
                LPARAM(&raw mut displays as isize),
            )
        };
        if !found.as_bool() || displays.is_empty() {
            return Err("No Windows display work areas could be read.".into());
        }
        Ok(displays)
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: The context was returned when setting this thread's DPI mode.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

fn wide(values: &[u16]) -> String {
    String::from_utf16_lossy(values.split(|value| *value == 0).next().unwrap_or_default())
}

fn rectangle(rect: RECT) -> Rect {
    Rect::from_edges(rect.left, rect.top, rect.right, rect.bottom)
}

unsafe extern "system" fn collect_display(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            ..MONITORINFO::default()
        },
        ..MONITORINFOEXW::default()
    };
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..DISPLAY_DEVICEW::default()
    };
    // SAFETY: Windows provides the monitor handle. Both outputs have valid
    // sizes, and szDevice is a nul-terminated string written by GetMonitorInfoW.
    unsafe {
        if GetMonitorInfoW(monitor, &raw mut info.monitorInfo).as_bool() {
            let device_found = EnumDisplayDevicesW(
                PCWSTR(info.szDevice.as_ptr()),
                0,
                &raw mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            );
            let device_id = wide(&device.DeviceID);
            let device_name = wide(&device.DeviceString);
            let fallback_name = wide(&info.szDevice);
            let id = if device_found.as_bool() && !device_id.is_empty() {
                device_id
            } else {
                fallback_name.clone()
            };
            let name = if device_found.as_bool() && !device_name.is_empty() {
                device_name
            } else {
                fallback_name
            };
            let displays = &mut *(data.0 as *mut Vec<Display>);
            displays.push(Display {
                id,
                name,
                work_area: rectangle(info.monitorInfo.rcWork),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
    }
    true.into()
}

struct WindowQuery<'a> {
    app: &'a AppId,
    windows: Vec<Window<(HWND, u32, String)>>,
    buffer: Vec<u16>,
}

impl WindowAccess for Desktop {
    type Handle = (HWND, u32, String);

    fn window_identity(&self, (_, pid, _): &Self::Handle, _app: &AppId) -> super::WindowIdentity {
        let mut buffer = vec![0; 32_768];
        super::WindowIdentity {
            app: app_of_pid(*pid, &mut buffer),
            ..super::WindowIdentity::default()
        }
    }

    fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
        let mut query = WindowQuery {
            app,
            windows: Vec::new(),
            buffer: vec![0; 32_768],
        };
        // SAFETY: EnumWindows synchronously passes the live query to its callback.
        unsafe { EnumWindows(Some(collect_window), LPARAM(&raw mut query as isize)) }
            .map_err(|error| format!("Could not read Windows application windows. {error}"))?;
        Ok(query.windows)
    }

    fn place(
        &self,
        (window, pid, title): &Self::Handle,
        app: &AppId,
        rect: Rect,
    ) -> Result<(), String> {
        verify_window(*window, *pid, app, title)?;
        // SAFETY: The window was just verified; check minimised/maximised state before moving.
        unsafe {
            if IsIconic(*window).as_bool() || IsZoomed(*window).as_bool() {
                return Err("Restore the window from minimised or maximised mode and activate the bench again.".into());
            }
        }
        // Moving onto a monitor with different scaling sends WM_DPICHANGED, and
        // per-monitor-aware apps then resize themselves by the DPI ratio. The
        // frame offsets also change with DPI, so once the window has landed on
        // the target monitor read them again and place it a second time.
        for _ in 0..2 {
            set_frame(*window, rect)?;
            for _ in 0..8 {
                if visible_frame(*window)
                    .or_else(|| outer_frame(*window))
                    .is_some_and(|frame| frame.near(rect, 2))
                {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(60));
            }
        }
        Err("The window did not accept the requested position or size. Check its minimum size and display scaling.".into())
    }

    fn focus(&self, (window, pid, title): &Self::Handle, app: &AppId) -> Result<(), String> {
        verify_window(*window, *pid, app, title)?;
        // SAFETY: The window was just verified as still owned by `app`.
        unsafe {
            let _ = SetForegroundWindow(*window);
        }
        Ok(())
    }
}

fn verify_window(window: HWND, pid: u32, app: &AppId, title: &str) -> Result<(), String> {
    // SAFETY: The window is an opaque handle. Check its owner again before
    // any side effects to avoid touching a window that replaced the match.
    unsafe {
        let mut current_pid = 0;
        GetWindowThreadProcessId(window, Some(&raw mut current_pid));
        if current_pid != pid
            || !process_matches(current_pid, app, &mut vec![0; 32_768])
            || window_title(window) != title
        {
            return Err("The window changed before it could be moved.".into());
        }
    }
    Ok(())
}

/// Places the painted frame at `rect`. SetWindowPos includes invisible resize
/// borders, so the offsets are measured at the window's current DPI.
fn set_frame(window: HWND, rect: Rect) -> Result<(), String> {
    let outer = outer_frame(window).ok_or("Could not read the Windows window bounds.")?;
    let frame = visible_frame(window).unwrap_or(outer);
    // SAFETY: The window is an opaque handle the caller has just verified.
    unsafe {
        SetWindowPos(
            window,
            None,
            rect.x - (frame.x - outer.x),
            rect.y - (frame.y - outer.y),
            (rect.width + outer.width - frame.width).max(1),
            (rect.height + outer.height - frame.height).max(1),
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS,
        )
    }
    .map_err(|error| {
        format!(
            "Windows denied the window move. Check whether the application is elevated. {error}"
        )
    })
}

fn window_title(window: HWND) -> String {
    let mut title = vec![0; 32_768];
    // SAFETY: GetWindowTextW takes the output length from the live slice.
    let length = unsafe { GetWindowTextW(window, &mut title) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

fn outer_frame(window: HWND) -> Option<Rect> {
    let mut bounds = RECT::default();
    // SAFETY: The output points to a live RECT.
    unsafe { GetWindowRect(window, &raw mut bounds) }.ok()?;
    Some(rectangle(bounds))
}

fn visible_frame(window: HWND) -> Option<Rect> {
    let mut bounds = RECT::default();
    // SAFETY: DWM writes a RECT for DWMWA_EXTENDED_FRAME_BOUNDS.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some(rectangle(bounds))
}

/// An app's name from its ID alone: the executable's file name, or the
/// package's application ID.
fn fallback_name(app: &AppId) -> String {
    match app {
        AppId::Exe { path } => {
            let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
            file.strip_suffix(".exe")
                .or_else(|| file.strip_suffix(".EXE"))
                .unwrap_or(file)
                .to_owned()
        }
        AppId::Aumid { id } => id
            .split_once('!')
            .map_or(id.as_str(), |(family, _)| family)
            .split('_')
            .next()
            .unwrap_or(id)
            .to_owned(),
        AppId::BundleId { id } | AppId::DesktopId { id } => id.clone(),
    }
}

/// Window classes of the desktop and of hosts that draw other apps'
/// windows, which no executable path launches again.
fn ignored_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "ApplicationFrameWindow"
            | "Windows.UI.Core.CoreWindow"
    )
}

fn class_name(window: HWND) -> String {
    let mut name = [0u16; 256];
    // SAFETY: GetClassNameW takes the output length from the live slice.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

/// Whether `window` is one a user arranges: visible and not cloaked or
/// minimised, without an owner, not a tool window, and titled.
fn normal_window(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: The window is an opaque handle; each output is a live value of
    // the size Win32 expects.
    unsafe {
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        IsWindowVisible(window).as_bool()
            && cloaked == 0
            && !IsIconic(window).as_bool()
            && GetWindow(window, GW_OWNER).is_err()
            && style & WS_EX_TOOLWINDOW.0 == 0
            && !window_title(window).trim().is_empty()
            && !ignored_class(&class_name(window))
    }
}

unsafe extern "system" fn collect_top(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: The pointer originates from the live vector in running_apps.
    let windows = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    windows.push(window);
    true.into()
}

unsafe extern "system" fn collect_window(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: The pointer originates from the live EnumWindows query.
    let query = unsafe { &mut *(data.0 as *mut WindowQuery<'_>) };
    let mut pid = 0;
    let mut cloaked = 0u32;
    // SAFETY: The pointers refer to live outputs of the Win32-specified sizes.
    unsafe {
        GetWindowThreadProcessId(window, Some(&raw mut pid));
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if IsWindowVisible(window).as_bool()
            && cloaked == 0
            && pid != std::process::id()
            && process_matches(pid, query.app, &mut query.buffer)
            && let Some(frame) = visible_frame(window).or_else(|| outer_frame(window))
        {
            let title = window_title(window);
            query.windows.push(Window {
                handle: (window, pid, title.clone()),
                frame,
                title,
            });
        }
    }
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_apps_fall_back_to_readable_names() {
        assert_eq!(
            fallback_name(&AppId::Exe {
                path: "C:\\Program Files\\Tool\\Tool.exe".into()
            }),
            "Tool"
        );
        assert_eq!(
            fallback_name(&AppId::Aumid {
                id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()
            }),
            "Microsoft.WindowsTerminal"
        );
        assert!(ignored_class("Progman"));
        assert!(!ignored_class("Chrome_WidgetWin_1"));
    }
}
