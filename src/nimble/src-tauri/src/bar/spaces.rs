//! Tracks native full-screen Spaces between AppKit notifications. AppKit's
//! window collection behaviour still applies if these optional calls are absent.

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};

struct Calls {
    connection: unsafe extern "C" fn() -> i32,
    current: unsafe extern "C" fn(i32, CFStringRef) -> u64,
    kind: unsafe extern "C" fn(i32, u64) -> i32,
}

fn calls() -> Option<&'static Calls> {
    static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
    CALLS
        .get_or_init(|| {
            // SAFETY: The path names the system framework already used by AppKit.
            let library = unsafe {
                libc::dlopen(
                    c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight".as_ptr(),
                    libc::RTLD_LAZY | libc::RTLD_LOCAL,
                )
            };
            if library.is_null() {
                return None;
            }
            let find = |name: &CStr| {
                // SAFETY: The framework handle is live, and names are NUL-terminated.
                let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
                (!symbol.is_null()).then_some(symbol)
            };
            // SAFETY: These signatures are the system calls used by existing macOS
            // window managers. Missing calls leave AppKit in charge of visibility.
            unsafe {
                Some(Calls {
                    connection: std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(
                        find(c"SLSMainConnectionID")?,
                    ),
                    current: std::mem::transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(i32, CFStringRef) -> u64,
                    >(find(c"SLSManagedDisplayGetCurrentSpace")?),
                    kind: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, u64) -> i32>(
                        find(c"SLSSpaceGetType")?,
                    ),
                })
            }
        })
        .as_ref()
}

/// Whether the display is showing a native full-screen app or split view.
pub(super) fn is_full_screen(id: &str) -> bool {
    let Some(calls) = calls() else {
        return false;
    };
    let uuid = CFString::new(id);
    // SAFETY: The display UUID stays live and this runs on the AppKit thread.
    unsafe {
        let connection = (calls.connection)();
        let space = (calls.current)(connection, uuid.as_concrete_TypeRef());
        space != 0 && (calls.kind)(connection, space) == 4
    }
}
