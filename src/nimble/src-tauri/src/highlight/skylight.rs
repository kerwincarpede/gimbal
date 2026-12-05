use std::{
    ffi::{CStr, c_void},
    sync::OnceLock,
};

use core_graphics::geometry::CGRect;

use super::Rect;

const WINDOW_MOVE: u32 = 806;
const WINDOW_RESIZE: u32 = 807;

type Handler = unsafe extern "C" fn(u32, *mut c_void, usize, *mut c_void);
type MainConnectionId = unsafe extern "C" fn() -> i32;
type RegisterNotifyProc = unsafe extern "C" fn(Handler, u32, *mut c_void) -> i32;
type RequestNotificationsForWindows = unsafe extern "C" fn(i32, *const u32, i32) -> i32;
type GetWindowBounds = unsafe extern "C" fn(i32, u32, *mut CGRect) -> i32;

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
            let library =
                unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if library.is_null() {
                return None;
            }
            let find = |name: &CStr| {
                let found = unsafe { libc::dlsym(library, name.as_ptr()) };
                (!found.is_null()).then_some(found)
            };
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

type OnChange = Box<dyn Fn(u32, Rect) + Send + Sync>;
static ON_CHANGE: OnceLock<OnChange> = OnceLock::new();

pub(super) fn start(on_change: impl Fn(u32, Rect) + Send + Sync + 'static) -> bool {
    let Some(calls) = calls() else {
        return false;
    };
    if ON_CHANGE.set(Box::new(on_change)).is_ok() {
        for event in [WINDOW_MOVE, WINDOW_RESIZE] {
            unsafe { (calls.register)(on_event, event, std::ptr::null_mut()) };
        }
    }
    true
}

pub(super) fn watch(window: u32) -> bool {
    let Some(calls) = calls().filter(|_| ON_CHANGE.get().is_some()) else {
        return false;
    };
    let list = [window];
    let count = i32::from(window != 0);
    let result = unsafe { (calls.request)((calls.main_connection)(), list.as_ptr(), count) };
    result == 0 && window != 0
}

pub(super) fn bounds(window: u32) -> Option<Rect> {
    let calls = calls()?;
    let mut frame = CGRect::default();
    let result = unsafe { (calls.bounds)((calls.main_connection)(), window, &raw mut frame) };
    let rect = Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    };
    (result == 0 && rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

fn event_window(data: *const c_void, length: usize) -> Option<u32> {
    if data.is_null() || length < size_of::<u32>() {
        return None;
    }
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
        assert!(calls().is_some());
    }
}
