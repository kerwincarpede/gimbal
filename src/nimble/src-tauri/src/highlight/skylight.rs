//! The window server's own events for the focused window on macOS, as
//! JankyBorders uses them: SkyLight tells Nimble each time that window moves
//! or resizes, by the mouse, the keyboard, a tiler or the app itself, and
//! gives its frame straight from the window server.
//!
//! These calls are private, so each one is looked up when first needed; on a
//! macOS without them the highlight follows Accessibility's notifications
//! alone. AppKit's own event loop delivers the events on the main thread.

use std::{
    ffi::{CStr, c_void},
    sync::OnceLock,
};

use core_graphics::geometry::CGRect;

use super::Rect;

/// The window server's events for a window moving and resizing.
const WINDOW_MOVE: u32 = 806;
const WINDOW_RESIZE: u32 = 807;

type Handler = unsafe extern "C" fn(u32, *mut c_void, usize, *mut c_void);
type MainConnectionId = unsafe extern "C" fn() -> i32;
type RegisterNotifyProc = unsafe extern "C" fn(Handler, u32, *mut c_void) -> i32;
type RequestNotificationsForWindows = unsafe extern "C" fn(i32, *const u32, i32) -> i32;
type GetWindowBounds = unsafe extern "C" fn(i32, u32, *mut CGRect) -> i32;

/// The SkyLight calls the highlight uses.
struct Calls {
    main_connection: MainConnectionId,
    register: RegisterNotifyProc,
    request: RequestNotificationsForWindows,
    bounds: GetWindowBounds,
}

fn calls() -> Option<&'static Calls> {
    static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
    CALLS
        .get_or_init(|| {
            let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
            // SAFETY: dlopen takes a NUL-terminated path; SkyLight is a system
            // framework AppKit has already loaded, so this only finds it.
            let library =
                unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if library.is_null() {
                return None;
            }
            let find = |name: &CStr| {
                // SAFETY: dlsym takes the live handle and a NUL-terminated name.
                let found = unsafe { libc::dlsym(library, name.as_ptr()) };
                (!found.is_null()).then_some(found)
            };
            // SAFETY: Each symbol is SkyLight's function of the type it is
            // turned into, as JankyBorders and yabai declare them.
            unsafe {
                Some(Calls {
                    main_connection: std::mem::transmute::<*mut c_void, MainConnectionId>(find(
                        c"SLSMainConnectionID",
                    )?),
                    register: std::mem::transmute::<*mut c_void, RegisterNotifyProc>(find(
                        c"SLSRegisterNotifyProc",
                    )?),
                    request: std::mem::transmute::<*mut c_void, RequestNotificationsForWindows>(
                        find(c"SLSRequestNotificationsForWindows")?,
                    ),
                    bounds: std::mem::transmute::<*mut c_void, GetWindowBounds>(find(
                        c"SLSGetWindowBounds",
                    )?),
                })
            }
        })
        .as_ref()
}

/// What to do when the window server moves or resizes a watched window:
/// its number and its new frame.
type OnChange = Box<dyn Fn(u32, Rect) + Send + Sync>;
static ON_CHANGE: OnceLock<OnChange> = OnceLock::new();

/// Starts hearing the window server, once for as long as Nimble runs. False
/// where SkyLight lacks the calls. Runs on the main thread.
pub(super) fn start(on_change: impl Fn(u32, Rect) + Send + Sync + 'static) -> bool {
    let Some(calls) = calls() else {
        return false;
    };
    if ON_CHANGE.set(Box::new(on_change)).is_ok() {
        for event in [WINDOW_MOVE, WINDOW_RESIZE] {
            // SAFETY: The handler matches SkyLight's notify procedure and
            // lives as long as Nimble; no context is passed.
            unsafe { (calls.register)(on_event, event, std::ptr::null_mut()) };
        }
    }
    true
}

/// Asks the window server for `window`'s moves and resizes, in place of the
/// window asked for before; `0` asks for none. False when it can't be
/// followed this way. Runs on the main thread.
pub(super) fn watch(window: u32) -> bool {
    let Some(calls) = calls().filter(|_| ON_CHANGE.get().is_some()) else {
        return false;
    };
    let list = [window];
    let count = i32::from(window != 0);
    // SAFETY: The list holds `count` window numbers and outlives the call.
    let result = unsafe { (calls.request)((calls.main_connection)(), list.as_ptr(), count) };
    result == 0 && window != 0
}

/// `window`'s frame in top-left global points, from the window server.
pub(super) fn bounds(window: u32) -> Option<Rect> {
    let calls = calls()?;
    let mut frame = CGRect::default();
    // SAFETY: The out pointer is a live local CGRect.
    let result = unsafe { (calls.bounds)((calls.main_connection)(), window, &raw mut frame) };
    let rect = Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    };
    (result == 0 && rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

/// The window number a move or resize event carries.
fn event_window(data: *const c_void, length: usize) -> Option<u32> {
    if data.is_null() || length < size_of::<u32>() {
        return None;
    }
    // SAFETY: SkyLight's move and resize events carry the window's number
    // first; the length was checked and the read needs no alignment.
    Some(unsafe { data.cast::<u32>().read_unaligned() })
}

unsafe extern "C" fn on_event(
    _event: u32,
    data: *mut c_void,
    length: usize,
    _context: *mut c_void,
) {
    let Some(window) = event_window(data, length) else {
        return;
    };
    if let (Some(on_change), Some(rect)) = (ON_CHANGE.get(), bounds(window)) {
        on_change(window, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_names_its_window_first() {
        let payload: [u32; 2] = [2464, 9];
        assert_eq!(
            event_window(payload.as_ptr().cast(), size_of_val(&payload)),
            Some(2464)
        );
        assert_eq!(event_window(payload.as_ptr().cast(), 2), None);
        assert_eq!(event_window(std::ptr::null(), 8), None);
    }

    #[test]
    fn the_window_server_s_calls_are_found_on_this_mac() {
        // Every macOS Nimble supports has them; a missing one would only
        // leave the highlight on Accessibility.
        assert!(calls().is_some());
    }
}
