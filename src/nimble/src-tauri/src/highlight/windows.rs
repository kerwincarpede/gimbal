//! Windows focus tracking for the highlight: WinEvent hooks follow the
//! foreground window, its moves and drags. When the settings allow it, the
//! window's own DWM border takes the colour instead of the overlay, and is
//! given back when focus moves on or Nimble stops.

use std::{
    cell::RefCell,
    mem::size_of,
    sync::{
        Mutex,
        atomic::{AtomicIsize, Ordering},
    },
};

use tauri::{AppHandle, Runtime};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
                DwmSetWindowAttribute,
            },
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::Threading::{
            GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{
                DispatchMessageW, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
                EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART,
                GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowTextW,
                GetWindowThreadProcessId, IsIconic, IsWindowVisible, MSG, OBJID_WINDOW,
                PostThreadMessageW, WINEVENT_OUTOFCONTEXT, WM_APP, WM_QUIT,
            },
        },
    },
    core::PWSTR,
};

use super::{Focused, Rect};

/// Asks the tracking thread to look at the foreground window again, as
/// after a settings change.
const WM_REFRESH: u32 = WM_APP + 0x4e;
/// DWMWA_COLOR_DEFAULT: the border colour Windows would draw itself.
const COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

/// The tracking thread's ID; `None` while stopped.
static THREAD: Mutex<Option<u32>> = Mutex::new(None);
/// The window whose DWM border Nimble coloured, or 0.
static BORDERED: AtomicIsize = AtomicIsize::new(0);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The DWM border colour for a window, when the border stands in for the mark.
type BorderColor = dyn Fn(&Focused) -> Option<u32>;

/// What the hook callback reports to, kept on the tracking thread because a
/// WinEvent callback carries no context.
struct Sink {
    report: Box<dyn Fn(Option<Focused>)>,
    drag: Box<dyn Fn(bool)>,
    border: Box<BorderColor>,
    foreground: isize,
    last: Option<Option<Focused>>,
}

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

pub(super) fn supported() -> bool {
    true
}

pub(super) fn start<R: Runtime>(app: AppHandle<R>) {
    let mut thread = lock(&THREAD);
    if let Some(id) = *thread {
        // Already tracking: look again, so new settings apply at once.
        // SAFETY: Posting to a thread ID has no memory effects.
        let _ = unsafe { PostThreadMessageW(id, WM_REFRESH, WPARAM(0), LPARAM(0)) };
        return;
    }
    let (ready, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: Returns the calling thread's ID.
        let id = unsafe { GetCurrentThreadId() };
        let _ = ready.send(id);
        run(app);
        let mut thread = lock(&THREAD);
        if *thread == Some(id) {
            *thread = None;
        }
    });
    *thread = started.recv().ok();
}

pub(super) fn stop() {
    if let Some(id) = lock(&THREAD).take() {
        // SAFETY: Posting to a thread ID has no memory effects.
        let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    // Give the border back here too, in case Nimble quits before the
    // tracking thread runs again.
    restore_border();
}

fn run<R: Runtime>(app: AppHandle<R>) {
    // SAFETY: Only this thread's DPI awareness changes, so the rectangles
    // read here are in physical pixels.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let report_app = app.clone();
    let drag_app = app.clone();
    let border_app = app.clone();
    SINK.with_borrow_mut(|sink| {
        *sink = Some(Sink {
            report: Box::new(move |focused| super::report(&report_app, focused)),
            drag: Box::new(move |dragging| super::report_drag(&drag_app, dragging)),
            border: Box::new(move |focused| super::native_border(&border_app, focused)),
            foreground: 0,
            last: None,
        });
    });
    // SAFETY: The hooks are out of context, so the callback runs on this
    // thread from its message loop below, and only touches SINK, which
    // lives on this thread.
    unsafe {
        let hooks = [
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
            SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_HIDE,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
        ];
        refresh(GetForegroundWindow());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_REFRESH && msg.hwnd.0.is_null() {
                SINK.with_borrow_mut(|sink| {
                    if let Some(sink) = sink {
                        sink.last = None;
                    }
                });
                refresh(GetForegroundWindow());
            } else {
                DispatchMessageW(&msg);
            }
        }
        for hook in hooks {
            if !hook.is_invalid() {
                let _ = UnhookWinEvent(hook);
            }
        }
    }
    restore_border();
    SINK.with_borrow_mut(|sink| {
        if let Some(sink) = sink.take() {
            (sink.report)(None);
        }
    });
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    let foreground = SINK.with_borrow(|sink| sink.as_ref().map_or(0, |sink| sink.foreground));
    let ours = hwnd.0 as isize == foreground;
    match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZEEND => refresh(hwnd),
        EVENT_SYSTEM_MOVESIZESTART | EVENT_SYSTEM_MOVESIZEEND if ours => {
            let dragging = event == EVENT_SYSTEM_MOVESIZESTART;
            SINK.with_borrow(|sink| {
                if let Some(sink) = sink {
                    (sink.drag)(dragging);
                }
            });
            if !dragging {
                refresh(hwnd);
            }
        }
        EVENT_SYSTEM_MINIMIZESTART | EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if ours => {
            // SAFETY: GetForegroundWindow has no preconditions.
            refresh(unsafe { GetForegroundWindow() })
        }
        EVENT_OBJECT_LOCATIONCHANGE if ours => refresh(hwnd),
        _ => {}
    }
}

/// Reports `hwnd` as the focused window, or colours its border instead.
fn refresh(hwnd: HWND) {
    let focused = if hwnd.0.is_null() {
        None
    } else {
        describe(hwnd)
    };
    // The highlight's rules (ignore list, full screen, Nimble's own
    // windows, drags, signals) decide whether the border may stand in.
    let border = focused.as_ref().and_then(|focused| {
        SINK.with_borrow(|sink| sink.as_ref().and_then(|sink| (sink.border)(focused)))
    });
    let previous = BORDERED.load(Ordering::SeqCst);
    if previous != 0 && (previous != hwnd.0 as isize || border.is_none()) {
        restore_border();
    }
    let native = border.is_some_and(|color| set_border(hwnd, color));
    if native {
        BORDERED.store(hwnd.0 as isize, Ordering::SeqCst);
    }
    // With the border drawn, the overlay draws nothing for this window.
    super::report_native(native);
    SINK.with_borrow_mut(|sink| {
        if let Some(sink) = sink {
            sink.foreground = hwnd.0 as isize;
            if sink.last.as_ref() != Some(&focused) {
                sink.last = Some(focused.clone());
                (sink.report)(focused);
            }
        }
    });
}

/// Sets the DWM border colour; fails before Windows 11 (build 22000),
/// whose DWM does not know the attribute, so the overlay draws instead.
fn set_border(hwnd: HWND, color: u32) -> bool {
    // SAFETY: The attribute is a COLORREF read from a live u32.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const color).cast(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
}

fn restore_border() {
    let previous = BORDERED.swap(0, Ordering::SeqCst);
    if previous != 0 {
        let _ = set_border(HWND(previous as *mut _), COLOR_DEFAULT);
    }
}

fn describe(hwnd: HWND) -> Option<Focused> {
    // SAFETY: Each call takes a window handle that may be stale, which
    // Windows reports as failure, and writes only to live locals.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || dialog(&class(hwnd)) {
            return None;
        }
        let mut bounds = RECT::default();
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let screen = GetMonitorInfoW(monitor, &raw mut info)
            .as_bool()
            .then_some(edges(info.rcMonitor));
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
        let window = edges(bounds);
        Some(Focused {
            // Physical pixels: one space across displays of mixed scale,
            // which the highlight converts per display.
            rect: to_logical(window, 1.0),
            app: exe_name(pid).unwrap_or_default(),
            title: title(hwnd),
            full_screen: screen.is_some_and(|screen| covers(window, screen)),
            pid,
            window: hwnd.0 as usize as u64,
        })
    }
}

fn class(hwnd: HWND) -> String {
    let mut text = [0u16; 256];
    // SAFETY: GetClassNameW takes the output length from the live slice.
    let length = unsafe { GetClassNameW(hwnd, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Whether a window class is the system's dialog box, as message boxes,
/// prompts and file pickers use: those get no mark.
pub(crate) fn dialog(class: &str) -> bool {
    class == "#32770"
}

fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 512];
    // SAFETY: GetWindowTextW takes the output length from the live slice.
    let length = unsafe { GetWindowTextW(hwnd, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// The process's executable file name, such as `Code.exe`.
fn exe_name(pid: u32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: The handle is checked and closed; size is the buffer's
    // capacity in UTF-16 units.
    let path = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        read.ok()?;
        String::from_utf16_lossy(&buffer[..size as usize])
    };
    Some(file_name(&path).to_owned())
}

/// The last part of a Windows path.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// A RECT as left, top, right, bottom.
fn edges(rect: RECT) -> (i32, i32, i32, i32) {
    (rect.left, rect.top, rect.right, rect.bottom)
}

/// Whether a window covers its whole monitor, as full-screen apps do.
pub(crate) fn covers(window: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) -> bool {
    window.0 <= monitor.0 && window.1 <= monitor.1 && window.2 >= monitor.2 && window.3 >= monitor.3
}

/// Physical left, top, right, bottom in logical points.
pub(crate) fn to_logical(edges: (i32, i32, i32, i32), scale: f64) -> Rect {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let (left, top, right, bottom) = edges;
    Rect {
        x: f64::from(left) / scale,
        y: f64::from(top) / scale,
        width: f64::from(right - left).max(0.0) / scale,
        height: f64::from(bottom - top).max(0.0) / scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_full_screen_only_when_it_covers_its_monitor() {
        let monitor = (0, 0, 1920, 1080);
        assert!(covers((0, 0, 1920, 1080), monitor));
        assert!(covers((-8, -8, 1928, 1088), monitor));
        assert!(!covers((0, 0, 1920, 1040), monitor));
        assert!(!covers((1920, 0, 3840, 1080), monitor));
    }

    #[test]
    fn physical_edges_become_points_by_the_monitor_s_scale() {
        assert_eq!(
            to_logical((300, 150, 1500, 1050), 1.5),
            Rect {
                x: 200.0,
                y: 100.0,
                width: 800.0,
                height: 600.0
            }
        );
        assert_eq!(to_logical((10, 10, 5, 5), 0.0).width, 0.0);
    }

    #[test]
    fn dialog_boxes_get_no_mark() {
        assert!(dialog("#32770"));
        assert!(!dialog("Chrome_WidgetWin_1"));
        assert!(!dialog("Notepad"));
    }

    #[test]
    fn the_app_is_the_executable_s_file_name() {
        assert_eq!(file_name(r"C:\Program Files\Code\Code.exe"), "Code.exe");
        assert_eq!(file_name("notepad.exe"), "notepad.exe");
    }
}
